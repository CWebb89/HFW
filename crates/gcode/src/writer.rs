//! Bead paths to machine commands.

use std::collections::HashMap;
use std::fmt::Write as _;

use hfw_config::{Flavor, PrintSequence, PrinterConfig, Seam};
use hfw_kernel::{Bounds, V2};
use hfw_toolpath::PlannedLayer;
use hfw_toolpath::{InLayerPolyline, Marker, MarkerKind, Painted, SeamPaint};
use hfw_walls::{Kind, Line};

use crate::error::GcodeError;
use crate::move_plan::{MoveKind, MovePlan, PlannedLayerMoves, PlannedMove};
use crate::route;
use crate::sparse_start::Footprints;

mod motion;
mod overhang;
mod top_rows;
use crate::time::{Move as TimedMove, Planner, Tune};

/// Print feature a path belongs to, in the order the machine prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// First-layer adhesion skirt.
    Skirt,
    /// First-layer adhesion brim, attached to the part.
    Brim,
    /// Skin printed over air, anchored at both ends.
    Bridge,
    /// Skin printed over sparse infill, the first solid layer above it. The
    /// reference's `Internal bridge`, with its own type marker and fan.
    InternalBridge,
    /// Sacrificial support column.
    Support,
    /// Dense support layers in contact with the part.
    SupportInterface,
    /// Outermost wall loop.
    Outer,
    /// Second and later wall loops.
    Inner,
    /// Bead from the medial axis, narrower than a nominal line.
    Thin,
    /// Solid top or bottom skin.
    Solid,
    /// Solid skin on the visible top surface.
    TopSolid,
    /// Sparse infill.
    Sparse,
    /// Slow, near-zero-flow pass that flattens a top surface.
    Ironing,
    /// A stroke the plate prints inside a layer that the model does not describe: a
    /// calibration band or its label. The label is the one both reference slicers use
    /// for custom G-code, so a viewer groups it the way its own slicer would.
    Custom,
}

impl Feature {
    /// True for both bridge classes: a stroke spanning a gap, anchored at both ends.
    ///
    /// They differ in what they name — an external bridge takes the overhang fan, an
    /// internal one the `internal_bridge_fan_speed` key — and not in how the stroke
    /// is laid out, so the geometry and the span rule ask this rather than testing one
    /// variant.
    pub fn is_bridge(self) -> bool {
        matches!(self, Feature::Bridge | Feature::InternalBridge)
    }

    /// `;TYPE:` label, matching the names OrcaSlicer and PrusaSlicer emit so
    /// that viewers, Moonraker and analytic tooling group features the same way.
    pub fn label(self) -> &'static str {
        match self {
            Feature::Skirt => "Skirt",
            Feature::Brim => "Brim",
            Feature::Bridge => "Bridge",
            Feature::InternalBridge => "Internal bridge",
            Feature::Support => "Support",
            Feature::SupportInterface => "Support interface",
            Feature::Outer => "Outer wall",
            Feature::Inner => "Inner wall",
            Feature::Thin => "Gap infill",
            Feature::Solid => "Internal solid infill",
            Feature::TopSolid => "Top surface",
            Feature::Sparse => "Sparse infill",
            Feature::Ironing => "Ironing",
            Feature::Custom => "Custom",
        }
    }

    fn rank(self, cfg: &PrinterConfig) -> i32 {
        match self {
            Feature::Skirt => -3,
            Feature::Brim => -2,
            Feature::Support | Feature::SupportInterface => -1,
            Feature::Outer => {
                if cfg.infill_first || cfg.inner_walls_first {
                    20
                } else {
                    0
                }
            }
            Feature::Inner => {
                if cfg.infill_first {
                    21
                } else {
                    10
                }
            }
            Feature::Thin => {
                if cfg.infill_first {
                    22
                } else if cfg.inner_walls_first {
                    0
                } else {
                    30
                }
            }
            Feature::Solid | Feature::TopSolid => {
                if cfg.infill_first {
                    0
                } else {
                    40
                }
            }
            Feature::Sparse => {
                if cfg.infill_first {
                    1
                } else {
                    41
                }
            }
            Feature::Ironing => 42,
            Feature::Bridge => 43,
            Feature::InternalBridge => 45,
            Feature::Custom => 44,
        }
    }
}

/// The object number of a path that belongs to the plate rather than a part.
///
/// Skirt and draft shield surround every part at once, so they cannot sit inside
/// one part's cancellation block without being cancelled with it.
pub const PLATE_OBJECT: u16 = u16::MAX;

/// One ordered bead path in machine coordinates.
#[derive(Clone, Debug)]
pub struct Path {
    /// Vertices in millimetres.
    pub pts: Vec<V2>,
    /// Extrusion width at each vertex.
    pub width: Vec<f64>,
    /// True when the path closes back onto its first vertex.
    pub closed: bool,
    /// Feature this path belongs to.
    pub feature: Feature,
    /// Print order rank; lower ranks print first.
    pub rank: i32,
    /// End-to-end bridge stroke length in millimetres, not the free gap; zero otherwise.
    pub span: f64,
    /// Extrusion multiplier for this path; 1.0 is normal flow.
    pub flow: f64,
    /// Share of this path that hangs over air, `0..=1`.
    pub overhang: f64,
    /// True when this closed wall loop sits inside another loop of the same
    /// wall index, so it bounds a hole rather than the part.
    pub hole: bool,
    /// Which object on the plate this path belongs to, `0` for a single part.
    ///
    /// Kept rather than folded into `rank` alone: the file needs a boundary the
    /// machine can cancel at, and a rank only says what prints first.
    pub object: u16,
}

/// Totals for one emitted file.
#[derive(Clone, Debug, Default)]
pub struct GcodeStats {
    /// Layers emitted.
    pub layers: usize,
    /// Deposited volume in cubic millimetres.
    pub volume_mm3: f64,
    /// Filament consumed in millimetres.
    pub filament_mm: f64,
    /// Filament consumed in grams.
    pub filament_g: f64,
    /// Estimated print time in seconds, without acceleration.
    pub est_seconds: f64,
    /// Total travel distance in millimetres.
    pub travel_mm: f64,
    /// Travels whose straight line crosses a perimeter already printed on the layer.
    ///
    /// Counted where the travel is emitted, so it is the file's own number rather
    /// than a plan's estimate of it.
    pub travel_crossings: usize,
    /// Retraction count.
    pub retractions: usize,
    /// Lowest printed XY.
    pub bbox_min: V2,
    /// Highest printed XY.
    pub bbox_max: V2,
    /// Highest printed Z.
    pub top_z: f64,
}

/// A finished G-code file and its totals.
#[derive(Clone, Debug)]
pub struct Gcode {
    /// Complete file contents.
    pub text: String,
    /// Totals for that file.
    pub stats: GcodeStats,
    /// Every move the file prints, recorded where it was written.
    ///
    /// The non-extruding moves carry no plastic and no `;TYPE:`, so they are not in the
    /// text in a form a preview can read back; the extruding ones carry the speed, flow,
    /// fan and temperature the writer chose. Recorded in the same pass as `text`, so the
    /// picture and the file cannot describe different plans.
    pub moves: MovePlan,
    /// Encoded thumbnails, in the order the profile asked for them.
    ///
    /// Present whether or not `text` carries them: the comment block is written
    /// for an ASCII file, and a binary file puts the same bytes in their own
    /// blocks instead of base64 in the header.
    pub thumbnails: Vec<crate::thumb::Image>,
}

/// Axis-aligned extent of a planned job.
#[derive(Clone, Copy, Debug)]
pub struct ModelExtent {
    /// Footprint in XY.
    pub xy: Bounds,
    /// Lowest layer bottom.
    pub min_z: f64,
    /// Highest layer top.
    pub max_z: f64,
}

impl ModelExtent {
    /// Measures the extent of the planned layers.
    pub fn of(layers: &[PlannedLayer]) -> ModelExtent {
        let mut xy = Bounds::empty();
        let (mut min_z, mut max_z) = (f64::INFINITY, f64::NEG_INFINITY);
        for layer in layers {
            for ring in &layer.reference {
                for p in ring {
                    xy.add(*p);
                }
            }
            if layer.bottom_z.is_finite() {
                min_z = min_z.min(layer.bottom_z);
                max_z = max_z.max(layer.print_z);
            }
        }
        if xy.is_empty() {
            xy.add(V2::ZERO);
        }
        ModelExtent {
            xy,
            min_z: if min_z.is_finite() { min_z } else { 0.0 },
            max_z: if max_z.is_finite() { max_z } else { 0.0 },
        }
    }
}

/// A run of path segments emitted as one machine move.
#[derive(Clone, Copy, Debug)]
enum Run {
    /// Straight move to the next vertex.
    Line { end: usize },
    /// `G2`/`G3` arc through the vertices up to and including `end`.
    Arc {
        start: usize,
        end: usize,
        centre: V2,
        clockwise: bool,
        length: f64,
    },
}

/// The circle through three points, or `None` when they are collinear.
fn circumcircle(a: V2, b: V2, c: V2) -> Option<(V2, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 {
        return None;
    }
    let (aa, bb, cc) = (a.dot(a), b.dot(b), c.dot(c));
    let ux = (aa * (b.y - c.y) + bb * (c.y - a.y) + cc * (a.y - b.y)) / d;
    let uy = (aa * (c.x - b.x) + bb * (a.x - c.x) + cc * (b.x - a.x)) / d;
    let centre = V2::new(ux, uy);
    Some((centre, centre.dist(a)))
}

/// Signed area of the turn at `b` along `a -> b -> c`; positive is a left turn.
fn turn_sign(a: V2, b: V2, c: V2) -> f64 {
    (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
}

/// The angle a chord sweeps about `centre`, signed the way the arc turns.
///
/// A single step is always well under a full turn, so the wrap is unambiguous:
/// clockwise steps come out negative and counter-clockwise ones positive.
fn step_sweep(centre: V2, from: V2, to: V2, clockwise: bool) -> f64 {
    let a0 = (from.y - centre.y).atan2(from.x - centre.x);
    let a1 = (to.y - centre.y).atan2(to.x - centre.x);
    let mut delta = a1 - a0;
    if clockwise {
        while delta >= 0.0 {
            delta -= std::f64::consts::TAU;
        }
    } else {
        while delta <= 0.0 {
            delta += std::f64::consts::TAU;
        }
    }
    delta
}

/// Splits a path into straight moves and arcs.
///
/// A run replaces straight lines only when every chord it covers lies within
/// `tolerance` of one circle, the turn is consistent in direction, and the run
/// spans at least two segments. That is the difference between a curve and a
/// staircase: a shape traced as forty chords comes out as a handful of arcs,
/// while a genuinely straight wall stays a `G1` because the circumcircle of
/// collinear points does not exist.
fn fit_runs(pts: &[V2], closed: bool, tolerance: f64) -> Vec<Run> {
    let n = pts.len();
    if n < 3 {
        return (0..n.saturating_sub(1))
            .map(|i| Run::Line { end: i + 1 })
            .collect();
    }
    let last = if closed { n } else { n - 1 };
    let at = |i: usize| pts[i % n];
    // A circle through three vertices that nearly coincide says nothing about the
    // path, and the arc it describes is one the printer cannot draw: `I0 J0`. A
    // radius at the scale of the tolerance is not worth an arc either — the line
    // it replaces is already inside it.
    let min_radius = (4.0 * tolerance).max(0.05);
    // An arc of a full turn or more describes the same two endpoints twice, so the
    // emitted `G2`/`G3` would sweep the short way and print a stub.
    let max_sweep = std::f64::consts::TAU - 0.05;
    let mut runs = Vec::with_capacity(n);
    let mut start = 0usize;
    while start < last {
        if start + 2 > last {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        }
        let (a, b, c) = (at(start), at(start + 1), at(start + 2));
        let turn = turn_sign(a, b, c);
        let Some((centre, radius)) = circumcircle(a, b, c) else {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        };
        if turn.abs() < 1e-9 || radius > 1e4 || radius < min_radius {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        }
        let sign = turn.signum();
        let clockwise = sign < 0.0;
        let fits = |from: V2, to: V2| {
            (from - centre).cross(to - centre) * sign > 0.
                && (centre.dist(to) - radius).abs() <= tolerance
                && radius - hfw_kernel::seg_closest(centre, from, to).0 <= tolerance
        };
        if !fits(a, b) || !fits(b, c) {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        }
        let mut sweep = step_sweep(centre, a, b, clockwise) + step_sweep(centre, b, c, clockwise);
        let mut end = start + 2;
        let mut outer = end;
        while end < last {
            let p = at(end + 1);
            if !fits(at(end), p) {
                break;
            }
            if turn_sign(at(end - 1), at(end), p).signum() != sign {
                break;
            }
            let step = step_sweep(centre, at(end), p, clockwise);
            if (sweep + step).abs() > max_sweep {
                break;
            }
            sweep += step;
            end += 1;
            outer = end;
        }
        if end <= start + 1 {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        }
        // A run that wanders — the path returns the way it came, or laps the
        // centre — covers more angle than its two endpoints describe. The emitted
        // arc would then be shorter than the moves it replaces, so the line keeps
        // its material and the arc does not.
        let direct = step_sweep(centre, a, at(outer), clockwise);
        if (direct - sweep).abs() > 2.0 * tolerance.max(0.01) {
            runs.push(Run::Line { end: start + 1 });
            start += 1;
            continue;
        }
        runs.push(Run::Arc {
            start,
            end: outer,
            centre,
            clockwise,
            length: sweep.abs() * radius,
        });
        start = outer;
    }
    runs
}

fn noise(i: usize, lane: u64) -> f64 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ lane;
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn perimeter(pts: &[V2], closed: bool) -> f64 {
    let n = pts.len();
    if n < 2 {
        return 0.0;
    }
    let segments = if closed { n } else { n - 1 };
    (0..segments).map(|i| pts[i].dist(pts[(i + 1) % n])).sum()
}

fn unit(p: V2) -> Option<V2> {
    let len = (p.x * p.x + p.y * p.y).sqrt();
    if len < 1e-12 {
        None
    } else {
        Some(V2::new(p.x / len, p.y / len))
    }
}

fn resample(pts: &[V2], width: &[f64], closed: bool, step: f64) -> (Vec<V2>, Vec<f64>) {
    let n = pts.len();
    if n < 2 || step <= 0.0 {
        return (pts.to_vec(), width.to_vec());
    }
    let segments = if closed { n } else { n - 1 };
    let mut out_pts = Vec::with_capacity(n);
    let mut out_w = Vec::with_capacity(n);
    for i in 0..segments {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let len = a.dist(b);
        out_pts.push(a);
        out_w.push(width[i]);
        if len <= step {
            continue;
        }
        let pieces = (len / step).ceil() as usize;
        for k in 1..pieces {
            let f = k as f64 / pieces as f64;
            out_pts.push(V2::new(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f));
            let wa = width[i];
            let wb = width[(i + 1) % n];
            out_w.push(wa + (wb - wa) * f);
        }
    }
    if !closed {
        out_pts.push(pts[n - 1]);
        out_w.push(width[n - 1]);
    }
    (out_pts, out_w)
}

fn displace_fuzzy(pts: &mut [V2], thickness: f64, point_dist: f64) {
    let n = pts.len();
    if n < 3 || thickness <= 0.0 {
        return;
    }
    let original = pts.to_vec();
    for i in 1..n {
        let prev = original[(i + n - 1) % n];
        let next = original[(i + 1) % n];
        let tangent = match unit(V2::new(next.x - prev.x, next.y - prev.y)) {
            Some(t) => t,
            None => continue,
        };
        let normal = V2::new(-tangent.y, tangent.x);
        let amp = (noise(i, 0x5EED) - 0.5) * 2.0 * thickness;
        let lane = noise(i.wrapping_mul(2_654_435_761), 0xF00D) * point_dist * 0.5;
        pts[i] = V2::new(
            original[i].x + normal.x * amp + tangent.x * lane,
            original[i].y + normal.y * amp + tangent.y * lane,
        );
    }
}

/// Resampled bead with a flow multiplier per point.
struct Scarved {
    pts: Vec<V2>,
    width: Vec<f64>,
    flow: Vec<f64>,
}

/// Graduates the two ends of a closed wall instead of butting them.
fn scarf(path: &Path, cfg: &PrinterConfig, z: f64) -> Option<Scarved> {
    if !path.closed || cfg.scarf_seam_length <= 0.0 {
        return None;
    }
    match cfg.scarf_seam_placement.as_str() {
        "everywhere" => {}
        "contours" if !path.hole => {}
        _ => return None,
    }
    let outer = path.feature == Feature::Outer;
    let inner = path.feature == Feature::Inner;
    if !outer && !(inner && cfg.scarf_seam_inner) {
        return None;
    }
    if cfg.scarf_seam_start_height > 0.0 && z < cfg.scarf_seam_start_height {
        return None;
    }
    if cfg.scarf_seam_only_on_smooth && !smooth_seam(&path.pts) {
        return None;
    }
    let step = if cfg.scarf_seam_max_segment > 0.0 {
        cfg.scarf_seam_max_segment
    } else {
        0.5
    };
    let (pts, width) = resample(&path.pts, &path.width, true, step);
    let n = pts.len();
    if n < 4 {
        return None;
    }
    let total = perimeter(&pts, true);
    if total <= 1e-6 {
        return None;
    }
    let reach = if cfg.scarf_seam_entire_loop {
        0.5 * total
    } else {
        cfg.scarf_seam_length.min(0.5 * total)
    };
    let mut flow = vec![1.0f64; n];
    let mut walked = 0.0;
    for i in 0..n {
        let through = walked / reach;
        let back = (total - walked) / reach;
        flow[i] = through.min(1.0).min(back).max(0.0);
        walked += pts[i].dist(pts[(i + 1) % n]);
    }
    for f in flow.iter_mut() {
        *f = f.max(0.15);
    }
    Some(Scarved { pts, width, flow })
}

/// True when the loop's first vertex, where the seam sits, turns by no more
/// than the corner threshold the reference slicers call smooth.
fn smooth_seam(pts: &[V2]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let incoming = (pts[0] - pts[n - 1]).norm();
    let outgoing = (pts[1] - pts[0]).norm();
    incoming.dot(outgoing).clamp(-1.0, 1.0).acos() <= 10f64.to_radians()
}

/// Flags the closed wall loops that bound a hole rather than the part.
///
/// A layer's loops are nested, so a loop is a hole when an odd number of wider
/// loops of its own wall class enclose it. `path_from` normalises winding for
/// the G-code, which is why nesting, not winding, decides.
fn mark_holes(paths: &mut [Path]) {
    let mut rings: Vec<(u8, f64, usize, V2)> = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let class = match p.feature {
            Feature::Outer => 0,
            Feature::Inner => 1,
            _ => continue,
        };
        if p.closed && p.pts.len() >= 3 {
            rings.push((
                class,
                hfw_kernel::ring_signed_area(&p.pts).abs(),
                i,
                p.pts[0],
            ));
        }
    }
    let mut holes = vec![false; paths.len()];
    for &(index, area, target, probe) in &rings {
        let depth = rings
            .iter()
            .filter(|&&(other, wider, id, _)| {
                other == index
                    && id != target
                    && wider > area
                    && hfw_kernel::ring_contains(&paths[id].pts, probe)
            })
            .count();
        holes[target] = depth % 2 == 1;
    }
    for (i, hole) in holes.into_iter().enumerate() {
        paths[i].hole = hole;
    }
}

/// Opens a closed loop by `gap` millimetres so the seam leaves a hole.
fn open_by_gap(pts: &[V2], width: &[f64], gap: f64) -> Option<(Vec<V2>, Vec<f64>)> {
    let total = perimeter(pts, true);
    if gap <= 0.0 || total <= gap * 2.0 {
        return None;
    }
    let target = total - gap;
    let n = pts.len();
    let mut walked = 0.0;
    let mut out_pts = Vec::with_capacity(n);
    let mut out_w = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let len = a.dist(b);
        if walked + len >= target {
            let f = (target - walked) / len;
            out_pts.push(a);
            out_w.push(width[i]);
            out_pts.push(V2::new(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f));
            let wb = width[(i + 1) % n];
            out_w.push(width[i] + (wb - width[i]) * f);
            return Some((out_pts, out_w));
        }
        out_pts.push(a);
        out_w.push(width[i]);
        walked += len;
    }
    None
}

/// The loop's rearmost vertex, on the bed's +Y side.
fn rear_index(pts: &[V2]) -> usize {
    let mut best = 0;
    for (i, p) in pts.iter().enumerate() {
        let b = pts[best];
        if p.y > b.y + 1e-9 || ((p.y - b.y).abs() <= 1e-9 && p.x > b.x) {
            best = i;
        }
    }
    best
}

/// A seam scatter derived from the loop itself, so it is reproducible and
/// still moves from layer to layer as the cross-section changes.
fn scatter_index(pts: &[V2]) -> usize {
    let first = pts[0];
    let mut h = (first.x.abs() * 1000.0) as u64;
    h ^= ((first.y.abs() * 1000.0) as u64).rotate_left(17);
    h ^= (pts.len() as u64).rotate_left(31);
    let h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h >> 7) as usize % pts.len()
}

/// How far below the rearmost vertex another vertex may sit and still count as
/// level with it when the seam is chosen, in millimetres.
const SEAM_BAND: f64 = 0.2;
/// The rear centre of each object footprint over the whole stack, in machine millimetres.
///
/// An aligned seam has to sit in the same place on every layer, so the place cannot be
/// read off one cross-section: a rear face that tapers alternately left and right offers
/// two rear candidates, the winner swaps from layer to layer, and the seam then wanders
/// across the part instead of stacking. Measured on the Benchy at `seam = aligned`, the
/// hull seam landed in 49 distinct millimetre positions over 240 layers before this.
/// The anchor is measured once, over every layer of the object, and each loop starts at
/// the vertex nearest it.
fn object_seam_anchors(layers: &[PlannedLayer], tx: f64, ty: f64) -> HashMap<u16, V2> {
    let mut boxes: HashMap<u16, (V2, V2)> = HashMap::new();
    for layer in layers {
        for line in &layer.paths {
            if !matches!(line.kind, Kind::Side(_)) || line.pts.is_empty() {
                continue;
            }
            for p in &line.pts {
                let q = V2::new(p.x + tx, p.y + ty);
                match boxes.get_mut(&line.object) {
                    Some((min, max)) => {
                        min.x = min.x.min(q.x);
                        min.y = min.y.min(q.y);
                        max.x = max.x.max(q.x);
                        max.y = max.y.max(q.y);
                    }
                    None => {
                        boxes.insert(line.object, (q, q));
                    }
                }
            }
        }
    }
    boxes
        .into_iter()
        .map(|(object, (min, max))| (object, V2::new(0.5 * (min.x + max.x), max.y)))
        .collect()
}

/// Starts each closed perimeter loop at the vertex nearest its object seam anchor.
///
/// Paint wins: a loop carrying an enforced seam point keeps it, and one carrying a
/// blocked point is left where [`path_from`] put it.
fn align_to_anchor(
    paths: &mut [Path],
    anchors: &HashMap<u16, V2>,
    painted: impl Fn(u16, &[V2]) -> Option<Vec<Painted>>,
) {
    for p in paths.iter_mut() {
        if !p.closed || p.pts.len() < 3 || !is_perimeter(p.feature) {
            continue;
        }
        let Some(anchor) = anchors.get(&p.object) else {
            continue;
        };
        let states = painted(p.object, &p.pts);
        if states
            .as_ref()
            .is_some_and(|states| states.contains(&Painted::Enforced))
        {
            continue;
        }
        let mut at = 0usize;
        let mut best = f64::INFINITY;
        for (k, q) in p.pts.iter().enumerate() {
            let d = q.dist(*anchor);
            if d < best {
                best = d;
                at = k;
            }
        }
        if at > 0 {
            p.pts.rotate_left(at);
            p.width.rotate_left(at);
        }
    }
}

/// The loop vertex at the rear of its own cross-section, on the bed's +Y side.
///
/// The rear-most vertex wins; vertices within [`SEAM_BAND`] of it count as level
/// and the one nearest the cross-section's centre line takes the seam. Ranking by
/// direction from the centre instead — the angle to +Y — misreads a wide, flat
/// cross-section: its two rear corners sit 33.0 and 34.9 degrees off the axis, so
/// the pick flips between them on a rounding error, and a point 7.7 mm lower wins
/// for being more nearly overhead. Both appear on the wall as a seam that jumps
/// instead of running straight, so the comparison here is between coordinates of
/// one loop, where tessellation only moves a vertex along the level it already
/// sits on.
/// Where a painted loop should start, in place of the profile's own choice.
///
/// An enforcer wins: the seam goes on a painted face, at its rear-most vertex so a
/// painted patch produces one straight seam rather than a seam that wanders inside
/// it. With no enforcer the profile's choice stands unless it landed on a blocked
/// facet, in which case the nearest unblocked vertex takes it. A loop whose every
/// vertex is blocked keeps the profile's choice — a seam has to start somewhere —
/// and `docs/PAINT.md` says so rather than pretending the paint was honoured.
fn painted_seam(
    pts: &[V2],
    z: f64,
    paint: &SeamPaint,
    reach: f64,
    chosen: Option<usize>,
) -> Option<usize> {
    let states: Vec<Painted> = pts
        .iter()
        .map(|p| paint.state([p.x, p.y, z], reach))
        .collect();
    let mut enforced: Option<usize> = None;
    for (index, state) in states.iter().enumerate() {
        if *state != Painted::Enforced {
            continue;
        }
        let better = match enforced {
            None => true,
            Some(best) => pts[index].y > pts[best].y,
        };
        if better {
            enforced = Some(index);
        }
    }
    if let Some(index) = enforced {
        return Some(index);
    }
    let chosen = chosen?;
    if states[chosen] != Painted::Blocked {
        return Some(chosen);
    }
    for step in 1..pts.len() {
        let ahead = (chosen + step) % pts.len();
        if states[ahead] != Painted::Blocked {
            return Some(ahead);
        }
        let behind = (chosen + pts.len() - step) % pts.len();
        if states[behind] != Painted::Blocked {
            return Some(behind);
        }
    }
    Some(chosen)
}

fn seam_index(pts: &[V2]) -> usize {
    let mut rearmost = f64::NEG_INFINITY;
    let mut left = f64::INFINITY;
    let mut right = f64::NEG_INFINITY;
    for p in pts {
        rearmost = rearmost.max(p.y);
        left = left.min(p.x);
        right = right.max(p.x);
    }
    let centre = 0.5 * (left + right);
    let mut best = 0;
    let mut best_key = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (i, p) in pts.iter().enumerate() {
        let level = if p.y >= rearmost - SEAM_BAND {
            0.0
        } else {
            -1.0
        };
        let key = (level, -(p.x - centre).abs());
        if key > best_key {
            best_key = key;
            best = i;
        }
    }
    best
}

/// Conservative path-level rise limit; the final pass also checks each move.
/// Falling rates require looking back from the next move, never raising this one.
fn limit_rate_slope(
    ordered: &[Path],
    lengths: &[f64],
    speeds: &mut [f64],
    cfg: &PrinterConfig,
    height: f64,
    prev: f64,
) -> f64 {
    let up = cfg.max_volumetric_rate_slope_positive;
    if up <= 0.0 {
        return prev;
    }
    let mut last = prev;
    for (i, path) in ordered.iter().enumerate() {
        let len = lengths[i];
        if len <= 1e-9 || path.feature == Feature::Ironing {
            continue;
        }
        let section = widest_section(path, cfg, height);
        if section > 1e-12 {
            speeds[i] = motion::rising_speed(speeds[i], section, len, last, up);
            last = section * speeds[i];
        }
    }
    last
}

/// Stretches a layer's speeds so it takes `target` seconds.
///
/// `proportional` scales every bead by one factor, which is the cheapest way to
/// buy time and the one that leaves the whole layer looking uniform. `uniform`
/// and `consistent_surface` spend the deficit on the fastest beads first, down to
/// the profile's floor, and reach for the walls only once the interior is spent;
/// `consistent_surface` holds back the band
/// [`PrinterConfig::cooling_perimeter_transition_distance`] millimetres wide next
/// to the wall, so the visible surface keeps its speed while the interior cools.
///
/// Returns the layer's time after the slowdown.
fn apply_cooling(
    ordered: &[&Path],
    speeds: &mut [f64],
    lengths: &[f64],
    cfg: &PrinterConfig,
    target: f64,
) -> f64 {
    let time = |speeds: &[f64]| -> f64 {
        lengths
            .iter()
            .zip(speeds)
            .map(|(len, speed)| len / speed.max(1e-9))
            .sum()
    };
    if target <= 0.0 {
        return time(speeds);
    }
    let floor_of = |nominal: f64| -> f64 {
        let by_factor = nominal * cfg.min_speed_factor;
        match cfg.min_print_speed {
            0.0 => {
                if cfg.slow_down_min_speed > 0.0 {
                    cfg.slow_down_min_speed
                        .min(nominal)
                        .max(by_factor.min(nominal))
                } else {
                    by_factor
                }
            }
            speed => speed.min(nominal).max(by_factor.min(nominal)),
        }
    };
    let mut current = time(speeds);
    if current >= target {
        return current;
    }
    if cfg.cooling_slowdown_logic == "proportional" {
        let factor = (current / target).clamp(cfg.min_speed_factor, 1.0);
        let nominal = speeds.to_vec();
        for (speed, was) in speeds.iter_mut().zip(nominal) {
            *speed = (was * factor).max(floor_of(was));
        }
        return time(speeds);
    }
    let mut wall_pts: Vec<(V2, V2)> = Vec::new();
    let band = cfg.cooling_perimeter_transition_distance;
    if cfg.cooling_slowdown_logic == "consistent_surface" && band > 0.0 {
        for p in ordered
            .iter()
            .filter(|p| matches!(p.feature, Feature::Outer | Feature::Inner))
        {
            for pair in p.pts.windows(2) {
                wall_pts.push((pair[0], pair[1]));
            }
            if p.closed && p.pts.len() > 2 {
                wall_pts.push((p.pts[p.pts.len() - 1], p.pts[0]));
            }
        }
    }
    let in_band = |p: &Path| -> bool {
        if wall_pts.is_empty() {
            return false;
        }
        let n = p.pts.len();
        let mid = if p.closed || n < 2 {
            p.pts[n / 2]
        } else {
            (p.pts[0] + p.pts[n - 1]) * 0.5
        };
        wall_pts
            .iter()
            .any(|&(a, b)| point_segment(mid, a, b) < band)
    };
    let wall = |p: &Path| matches!(p.feature, Feature::Outer | Feature::Inner | Feature::Thin);
    let order: Vec<usize> = (0..ordered.len()).collect();
    let pass = |order: &[usize], pat: &dyn Fn(&Path) -> bool| -> Vec<usize> {
        let mut out: Vec<usize> = order.iter().copied().filter(|&i| pat(ordered[i])).collect();
        out.sort_by(|&a, &b| {
            speeds[b]
                .partial_cmp(&speeds[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    };
    let interior = |p: &Path| !wall(p) && !in_band(p);
    let rest = |p: &Path| wall(p) || in_band(p);
    let mut deficit = target - current;
    for pass in [pass(&order, &interior), pass(&order, &rest)] {
        for i in pass {
            if deficit <= 1e-9 {
                break;
            }
            let nominal = speeds[i];
            let floor = floor_of(nominal);
            if nominal <= floor {
                continue;
            }
            let len = lengths[i];
            let now = len / nominal;
            let at_floor = len / floor;
            let extra = at_floor - now;
            if extra <= deficit {
                speeds[i] = floor;
                deficit -= extra;
            } else {
                speeds[i] = (len / (now + deficit)).max(floor);
                deficit = 0.0;
            }
        }
    }
    current = time(speeds);
    current
}

/// Distance from `p` to the segment `a`-`b`.
fn point_segment(p: V2, a: V2, b: V2) -> f64 {
    let ab = b - a;
    let len2 = ab.dot(ab);
    if len2 <= 1e-12 {
        return p.dist(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.dist(a + ab * t)
}

fn trim_open(pts: &[V2], width: &[f64], floor: f64) -> Option<(Vec<V2>, Vec<f64>)> {
    let first = width.iter().position(|&x| x >= floor)?;
    let last = width.iter().rposition(|&x| x >= floor)?;
    if last <= first {
        return None;
    }
    let mut out_pts = Vec::new();
    let mut out_width = Vec::new();
    if first > 0 {
        let t = (floor - width[first - 1]) / (width[first] - width[first - 1]);
        out_pts.push(pts[first - 1].lerp(pts[first], t));
        out_width.push(floor);
    }
    for k in first..=last {
        out_pts.push(pts[k]);
        out_width.push(width[k].max(floor));
    }
    if last + 1 < pts.len() {
        let t = (width[last] - floor) / (width[last] - width[last + 1]);
        out_pts.push(pts[last].lerp(pts[last + 1], t));
        out_width.push(floor);
    }
    Some((out_pts, out_width))
}

/// Area under a closed polyline, in mm².
fn ring_area(pts: &[V2]) -> f64 {
    let n = pts.len();
    let mut total = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        total += a.x * b.y - b.x * a.y;
    }
    (total * 0.5).abs()
}

/// True when a closed path encloses less than a bead is worth printing.
///
/// The wall generator's offset ladder can leave a ring that collapsed: three vertices on top of one
/// another, enclosing nothing. Printed, that is a blob where the nozzle sat still; previewed, it is a
/// small tab standing off the wall, and on an aligned seam one appears at the same place on every
/// layer, so the tabs read as a column of blocks up the side of the part. A ring whose area is under
/// a quarter of one bead's area cannot hold a bead.
fn is_degenerate_ring(pts: &[V2], width: f64) -> bool {
    if pts.len() < 3 || width <= 0.0 {
        return pts.len() < 3;
    }
    ring_area(pts) < 0.25 * width * width
}

/// Drops the out-and-back excursions that a contour can carry: a pair of segments that leaves
/// the line and comes straight back, no longer than `limit` millimetres.
///
/// A slice of a curved surface can leave a sliver on its contour — a point a few tenths of a
/// millimetre off the path, with the path continuing on the far side. Printed, that is a bead
/// that goes out and comes back, which is plastic in the wrong place; in a preview it is a tab
/// standing out of the wall, and on an aligned seam it is one tab per layer in the same place, so
/// it reads as a column of blocks up the side of the part.
///
/// The test is deliberately narrow: the vertex doubles back (`cos < -0.5`, a turn past 120
/// degrees) **and** one of its two segments is shorter than `limit`. A rectangular feature's
/// corner turns by 90 degrees, so it survives untouched however short its sides are.
fn drop_slivers(pts: &mut Vec<V2>, width: &mut Vec<f64>, limit: f64) {
    if pts.len() < 4 || limit <= 0.0 {
        return;
    }
    let n = pts.len();
    let mut keep = vec![true; n];
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let next = (i + 1) % n;
        let here = pts[i];
        let (a, b) = (here - pts[prev], pts[next] - here);
        let (la, lb) = (a.len(), b.len());
        if la <= 0.0 || lb <= 0.0 {
            continue;
        }
        let cosine = (a.dot(b) / (la * lb)).clamp(-1.0, 1.0);
        if cosine < -0.5 && la.min(lb) < limit {
            keep[i] = false;
        }
    }
    if keep.iter().all(|k| *k) {
        return;
    }
    let mut out_pts = Vec::with_capacity(n);
    let mut out_width = Vec::with_capacity(n);
    for (i, k) in keep.iter().enumerate() {
        if *k {
            out_pts.push(pts[i]);
            out_width.push(width[i]);
        }
    }
    // Never leave a loop too short to be one.
    if out_pts.len() >= 3 {
        *pts = out_pts;
        *width = out_width;
    }
}

/// The `;TYPE:` feature a bead belongs to.
///
/// The preview and the file share this one mapping, so a viewer cannot group a
/// path differently from the G-code a printer runs.
pub fn feature_of(kind: Kind) -> Feature {
    match kind {
        Kind::Side(0) => Feature::Outer,
        Kind::Side(_) => Feature::Inner,
        Kind::Middle => Feature::Thin,
        Kind::Solid => Feature::Solid,
        Kind::TopSolid => Feature::TopSolid,
        Kind::Infill => Feature::Sparse,
        Kind::Brim => Feature::Brim,
        Kind::Bridge | Kind::BridgeAnchor => Feature::Bridge,
        Kind::InternalBridge => Feature::InternalBridge,
        Kind::Support => Feature::Support,
        Kind::SupportInterface => Feature::SupportInterface,
        Kind::Ironing => Feature::Ironing,
    }
}

fn path_from(
    line: &Line,
    tx: f64,
    ty: f64,
    z: f64,
    paint: Option<&SeamPaint>,
    cfg: &PrinterConfig,
) -> Option<Path> {
    let mut pts: Vec<V2> = line
        .pts
        .iter()
        .map(|p| V2::new(p.x + tx, p.y + ty))
        .collect();
    let mut width = line.width.clone();
    if line.closed {
        for w in width.iter_mut() {
            *w = w.max(cfg.min_bead_width);
        }
    } else if matches!(line.kind, Kind::Side(_) | Kind::Middle) {
        let trimmed = trim_open(&pts, &width, cfg.min_bead_width)?;
        pts = trimmed.0;
        width = trimmed.1;
    }
    if line.closed && hfw_kernel::ring_signed_area(&pts) < 0.0 {
        pts.reverse();
        width.reverse();
    }
    let feature = feature_of(line.kind);
    let span = if feature.is_bridge() && pts.len() > 1 {
        pts[0].dist(pts[pts.len() - 1])
    } else {
        0.0
    };
    let mut path = Path {
        pts,
        width,
        closed: line.closed,
        feature,
        rank: object_rank(
            line.object,
            match line.kind {
                Kind::BridgeAnchor => feature.rank(cfg) - 1,
                _ => feature.rank(cfg),
            },
        ),
        span,
        overhang: line.overhang,
        hole: false,
        object: line.object,
        flow: if feature == Feature::Ironing {
            cfg.ironing_flow
        } else {
            line.flow
        },
    };
    // A ring the offsets collapsed encloses no bead: printing it puts a blob where the nozzle stood
    // still, and showing it puts a tab on the wall at the same place on every layer.
    if path.closed && is_degenerate_ring(&path.pts, cfg.line_width) {
        return None;
    }
    // A sliver is not printable, and on an aligned seam it stacks into a visible column of tabs.
    drop_slivers(&mut path.pts, &mut path.width, cfg.min_bead_width * 1.5);
    if path.closed && path.pts.len() >= 3 {
        let at = match cfg.seam {
            Seam::Aligned => Some(seam_index(&path.pts)),
            Seam::Rear => Some(rear_index(&path.pts)),
            Seam::Random => Some(scatter_index(&path.pts)),
            Seam::Nearest => None,
        };
        let at = match (paint, line.kind) {
            (Some(paint), Kind::Side(0)) if !paint.is_empty() => {
                let model: Vec<V2> = path
                    .pts
                    .iter()
                    .map(|p| V2::new(p.x - tx, p.y - ty))
                    .collect();
                painted_seam(&model, z, paint, cfg.line_width, at)
            }
            _ => at,
        };
        if let Some(at) = at {
            path.pts.rotate_left(at);
            path.width.rotate_left(at);
        }
    }
    if path.closed && cfg.staggered_inner_seams {
        if let Kind::Side(index) = line.kind {
            if index > 0 {
                let by = path.pts.len() / (index as usize + 1) + 1;
                let by = by % path.pts.len();
                path.pts.rotate_left(by);
                path.width.rotate_left(by);
            }
        }
    }
    let fuzzy = match cfg.fuzzy_skin.as_str() {
        "all" => matches!(line.kind, Kind::Side(_)),
        "external" => matches!(line.kind, Kind::Side(0)),
        _ => false,
    };
    if fuzzy && line.closed && cfg.fuzzy_skin_thickness > 0.0 {
        let (mut pts, mut width) = resample(
            &path.pts,
            &path.width,
            true,
            cfg.fuzzy_skin_point_dist.max(0.01),
        );
        displace_fuzzy(
            &mut pts,
            cfg.fuzzy_skin_thickness,
            cfg.fuzzy_skin_point_dist,
        );
        if pts.len() == width.len() && pts.len() >= 3 {
            width
                .iter_mut()
                .for_each(|w| *w = w.max(cfg.min_bead_width));
            path.pts = pts;
            path.width = width;
        }
    }
    Some(path)
}

/// How many nearby entry points of one loop are worth testing.
const ENTRY_CANDIDATES: usize = 8;

/// True when the straight travel `a`-`b` crosses one of `segments`.
///
/// Fallback for paths with a single overhang value.
fn curled_obstacles(p: &Path, out: &mut Vec<Vec<V2>>) {
    if p.overhang > 0. {
        let n = p.pts.len();
        let segments = if p.closed { n } else { n.saturating_sub(1) };
        for i in 0..segments {
            overhang::obstacle(out, p.pts[i], p.pts[(i + 1) % n], p.width[i]);
        }
    }
}

/// A touch at an endpoint is not a crossing: an infill line that starts on the
/// wall it was clipped by must not be pushed away from it.
fn crosses(a: V2, b: V2, segments: &[(V2, V2)]) -> bool {
    let lo = V2::new(a.x.min(b.x), a.y.min(b.y));
    let hi = V2::new(a.x.max(b.x), a.y.max(b.y));
    segments.iter().any(|&(c, d)| {
        // A move that *begins* on a printed segment has not crossed it. After a wipe the
        // nozzle sits in the middle of the bead it just laid, so every following travel
        // starts on a segment and was being counted as crossing it: with `wipe` on, the
        // Benchy's count read 1 338 against 931 without it (`verify.rs` makes the same
        // exclusion, which is what keeps the two counts equal).
        if point_near(a, c, d, START_ON_TOLERANCE) {
            return false;
        }
        let slo = V2::new(c.x.min(d.x), c.y.min(d.y));
        let shi = V2::new(c.x.max(d.x), c.y.max(d.y));
        if shi.x < lo.x || slo.x > hi.x || shi.y < lo.y || slo.y > hi.y {
            return false;
        }
        straddles_edges(a, b, c, d)
    })
}

/// How close a move's start has to be to a printed segment to be starting on it.
const START_ON_TOLERANCE: f64 = 0.02;

/// True when `p` lies within `tol` of the segment `c`–`d`.
fn point_near(p: V2, c: V2, d: V2, tol: f64) -> bool {
    let (dx, dy) = (d.x - c.x, d.y - c.y);
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-18 {
        return ((p.x - c.x).powi(2) + (p.y - c.y).powi(2)).sqrt() <= tol;
    }
    let t = (((p.x - c.x) * dx + (p.y - c.y) * dy) / len2).clamp(0.0, 1.0);
    let foot = V2::new(c.x + t * dx, c.y + t * dy);
    p.dist(foot) <= tol
}

/// True when two segments cross, with a touch at an endpoint not counting.
fn straddles_edges(a: V2, b: V2, c: V2, d: V2) -> bool {
    let orient =
        |p: V2, q: V2, r: V2| -> f64 { (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x) };
    let straddles = |p: f64, q: f64| -> bool { (p > 1e-9 && q < -1e-9) || (p < -1e-9 && q > 1e-9) };
    straddles(orient(a, b, c), orient(a, b, d)) && straddles(orient(c, d, a), orient(c, d, b))
}

/// True when the travel `a`-`b` passes through the ring.
fn ring_crosses(a: V2, b: V2, ring: &[V2]) -> bool {
    let n = ring.len();
    if n < 2 {
        return false;
    }
    (0..n).any(|i| straddles_edges(a, b, ring[i], ring[(i + 1) % n]))
}

/// The loop's nearest entry point to `pos`, then the rest in order.
fn entry_candidates(p: &Path, pos: V2) -> Vec<(usize, f64)> {
    let mut ranked: Vec<(usize, f64)> = p.pts.iter().map(|q| q.dist(pos)).enumerate().collect();
    ranked.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked.truncate(ENTRY_CANDIDATES);
    ranked
}

fn nearest_entry(p: &Path, pos: V2) -> f64 {
    p.pts
        .iter()
        .map(|q| q.dist(pos))
        .fold(f64::INFINITY, f64::min)
}

fn is_perimeter(f: Feature) -> bool {
    matches!(f, Feature::Outer | Feature::Inner | Feature::Thin)
}

/// Cross-section of one path, in square millimetres.
///
/// Walls round off into the corners they do not fill, and both reference slicers
/// subtract that area from a perimeter's flow. A gap strand is the exception: it
/// fills a slot whose corners its neighbours already own, so it deposits the
/// rectangle. Solid skin rows are lapped into each other by the same groove, so
/// they take the corner treatment too and together still lay one layer of
/// plastic. Sparse infill and bridges do not get the corner treatment: they are
/// separate strands. The planner's volume figures come from
/// `hfw_toolpath::section_area`, which draws the line in the same place.
fn section_area(feature: Feature, width: f64, height: f64) -> f64 {
    if matches!(
        feature,
        Feature::Outer | Feature::Inner | Feature::Solid | Feature::TopSolid
    ) {
        crate::bead_area(width, height)
    } else {
        width * height
    }
}

/// The entry a path should take, as `(index, reverse)`, or `None` to keep its own.
///
/// A closed loop may be entered at any vertex and an open line at either end, so
/// the choice is scored over the pair of travels it touches: the one arriving and
/// the one leaving towards `next`. Scoring only the arrival loses, because moving
/// an entry moves the exit, and the next travel inherits it. `cap` limits how much
/// extra travel is worth it, and zero means no limit, which is the dialect default.
fn choose_entry(
    path: &Path,
    from: V2,
    drawn: &[(V2, V2)],
    cap: f64,
    next: Option<V2>,
) -> Option<(usize, bool)> {
    if path.pts.len() < 2 || drawn.is_empty() {
        return None;
    }
    let score = |entry: V2, exit: V2| -> usize {
        usize::from(crosses(from, entry, drawn))
            + match next {
                Some(next) => usize::from(crosses(exit, next, drawn)),
                None => 0,
            }
    };
    let last = path.pts.len() - 1;
    let keep_exit = if path.closed {
        path.pts[0]
    } else {
        path.pts[last]
    };
    let keep = score(path.pts[0], keep_exit);
    if keep == 0 {
        return None;
    }
    let nearest = nearest_entry(path, from);
    let mut best: Option<(usize, usize, bool, f64)> = None;
    if path.closed {
        for (at, d) in entry_candidates(path, from) {
            if cap > 0.0 && d - nearest > cap {
                continue;
            }
            let entry = path.pts[at];
            let cost = score(entry, entry);
            let better = best.is_none_or(|(c, _, _, bd)| cost < c || (cost == c && d < bd));
            if cost < keep && better {
                best = Some((cost, at, false, d));
            }
        }
    }
    if !path.closed {
        let d = path.pts[last].dist(from);
        let fits = cap <= 0.0 || d - nearest <= cap;
        let cost = score(path.pts[last], path.pts[0]);
        let better = best.is_none_or(|(c, _, _, bd)| cost < c || (cost == c && d < bd));
        if fits && cost < keep && better {
            best = Some((cost, 0, true, d));
        }
    }
    best.map(|(_, at, reverse, _)| (at, reverse))
}

/// Rank spacing that keeps one object's paths ahead of the next object's.
///
/// Features rank within `-3..=43`, so a stride of 1000 leaves room for future
/// features without letting one object's order leak into another's. Support and
/// skirt ranks are negative, which is why a later object's support still lands
/// after the previous object's infill.
const OBJECT_RANK_STRIDE: i32 = 1000;

fn object_rank(object: u16, rank: i32) -> i32 {
    i32::from(object) * OBJECT_RANK_STRIDE + rank
}

/// How many of the nearest candidates are checked for a crossing before picking.
///
/// Ordering is greedy, so a crossing-free move has to be found among the paths that are
/// near enough to be worth visiting next. Twelve is the width of that window: wide enough
/// that on the torus the router is left with almost nothing it can do better, narrow
/// enough that the check costs a few segment tests per emitted path rather than thousands.
const ORDER_WINDOW: usize = 12;

fn order(paths: Vec<Path>, pos: V2, seam: Seam, walls: &[(V2, V2)]) -> (Vec<Path>, V2, f64) {
    order_runs(
        paths.into_iter().map(top_rows::Run::Single).collect(),
        pos,
        seam,
        walls,
    )
}

fn order_runs(
    mut paths: Vec<top_rows::Run>,
    mut pos: V2,
    seam: Seam,
    walls: &[(V2, V2)],
) -> (Vec<Path>, V2, f64) {
    let mut out = Vec::with_capacity(paths.len());
    let mut travel = 0.0;
    while !paths.is_empty() {
        let mut pick = 0;
        let mut best = f64::INFINITY;
        let mut reverse = false;
        let mut ranking: Vec<(f64, usize, bool)> = Vec::with_capacity(paths.len());
        for (i, run) in paths.iter().enumerate() {
            let p = run.head();
            let (d, rev) = if p.closed {
                if seam == Seam::Nearest {
                    (nearest_entry(p, pos), false)
                } else {
                    (p.pts[0].dist(pos), false)
                }
            } else {
                let start = run.entry(pos, false).dist(pos);
                let end = run.entry(pos, true).dist(pos);
                if end < start {
                    (end, true)
                } else {
                    (start, false)
                }
            };
            ranking.push((d, i, rev));
            if d < best {
                best = d;
                pick = i;
                reverse = rev;
            }
        }
        // A move into an enclosed interior crosses the wall that encloses it whatever the
        // route does, so no router can remove it - but the *order* can, by putting that move
        // where the wall is already behind it. Among the nearest candidates, the first whose
        // straight move crosses nothing wins; failing that the nearest, as before.
        if !walls.is_empty() && ranking.len() > 1 {
            ranking.sort_by(|a, b| a.0.total_cmp(&b.0));
            let start_of = |i: usize, rev: bool| -> V2 {
                let p = paths[i].head();
                if p.closed {
                    let mut nearest = f64::INFINITY;
                    let mut at = p.pts[0];
                    for q in p.pts.iter() {
                        let d = q.dist(pos);
                        if d < nearest {
                            nearest = d;
                            at = *q;
                        }
                    }
                    at
                } else {
                    paths[i].entry(pos, rev)
                }
            };
            for &(d, i, rev) in ranking.iter().take(ORDER_WINDOW) {
                let from = start_of(i, rev);
                if !crosses(pos, from, walls) {
                    pick = i;
                    reverse = rev;
                    best = d;
                    break;
                }
            }
        }
        let run = paths.swap_remove(pick);
        let mut p = match run {
            top_rows::Run::Single(p) => p,
            top_rows::Run::Rows {
                mut paths,
                either_side,
            } => {
                if reverse {
                    paths.reverse();
                }
                let flip = if either_side {
                    paths[0].pts[1].dist(pos) < paths[0].pts[0].dist(pos)
                } else {
                    reverse
                };
                for mut row in paths {
                    if flip {
                        row.pts.reverse();
                        row.width.reverse();
                    }
                    travel += pos.dist(row.pts[0]);
                    pos = row.pts[1];
                    out.push(row);
                }
                continue;
            }
        };
        if p.closed && seam == Seam::Nearest {
            let mut at = 0;
            let mut nearest = f64::INFINITY;
            for (i, q) in p.pts.iter().enumerate() {
                let d = q.dist(pos);
                if d < nearest {
                    nearest = d;
                    at = i;
                }
            }
            p.pts.rotate_left(at);
            p.width.rotate_left(at);
        }
        if reverse {
            p.pts.reverse();
            p.width.reverse();
        }
        travel += best;
        pos = if p.closed {
            p.pts[0]
        } else {
            p.pts[p.pts.len() - 1]
        };
        out.push(p);
    }
    (out, pos, travel)
}

/// Emits one rank group and carries the position and the travel forward.
fn emit(
    group: Vec<Path>,
    ordered: &mut Vec<Path>,
    sim: &mut V2,
    travel_total: &mut f64,
    cfg: &PrinterConfig,
    walls: &[(V2, V2)],
) {
    let (o, end, travelled) = if !cfg.avoid_crossing_perimeters
        && cfg
            .top_fill_pattern
            .trim()
            .eq_ignore_ascii_case("rectilinear")
        && group.iter().any(|p| p.feature == Feature::TopSolid)
    {
        let runs = top_rows::group(group, walls, cfg.retract_min_travel);
        let (mut paths, end, travel) = order_runs(runs, *sim, cfg.seam, &[]);
        let saved = top_rows::compact(&mut paths, walls, cfg);
        (paths, end, travel - saved)
    } else {
        let check_walls =
            if cfg.avoid_crossing_perimeters || group.first().is_some_and(|p| p.rank < 0) {
                walls
            } else {
                &[]
            };
        order(group, *sim, cfg.seam, check_walls)
    };
    ordered.extend(o);
    *sim = end;
    *travel_total += travelled;
}
/// Emits a layer island by island and carries the position and the travel forward.
fn emit_islands(
    part: Vec<Path>,
    ordered: &mut Vec<Path>,
    sim: &mut V2,
    travel_total: &mut f64,
    seam: Seam,
    walls: &[(V2, V2)],
    line_width: f64,
) {
    let (o, end, travelled) = order_islands(part, *sim, seam, walls, line_width);
    ordered.extend(o);
    *sim = end;
    *travel_total += travelled;
}
/// Splits a rank-sorted layer into one group per rank, in the order they print.
fn rank_groups(paths: Vec<Path>) -> Vec<Vec<Path>> {
    let mut groups: Vec<Vec<Path>> = Vec::new();
    for p in paths {
        match groups.last_mut() {
            Some(group) if group[0].rank == p.rank => group.push(p),
            _ => groups.push(vec![p]),
        }
    }
    groups
}

/// The segments a path draws, as start and end pairs.
fn path_segments(p: &Path) -> Vec<(V2, V2)> {
    let n = p.pts.len();
    if n < 2 {
        return Vec::new();
    }
    let last = if p.closed { n } else { n - 1 };
    (0..last).map(|k| (p.pts[k], p.pts[(k + 1) % n])).collect()
}

/// True when two segments come within `margin` of each other.
///
/// The axis tests are the cheap rejection: if the boxes of the two segments are further
/// apart than the margin along either axis, no part of them is close enough.
fn segments_touch(a: (V2, V2), b: (V2, V2), margin: f64) -> bool {
    let ((a1, a2), (b1, b2)) = (a, b);
    let gap_x = (b1.x.min(b2.x) - a1.x.max(a2.x)).max(a1.x.min(a2.x) - b1.x.max(b2.x));
    let gap_y = (b1.y.min(b2.y) - a1.y.max(a2.y)).max(a1.y.min(a2.y) - b1.y.max(b2.y));
    if gap_x > margin || gap_y > margin {
        return false;
    }
    if crosses(a1, a2, &[(b1, b2)]) {
        return true;
    }
    point_segment(b1, a1, a2) <= margin
        || point_segment(b2, a1, a2) <= margin
        || point_segment(a1, b1, b2) <= margin
        || point_segment(a2, b1, b2) <= margin
}

/// True when two footprints come within `margin` of each other.
fn footprints_touch(a: &[(V2, V2)], b: &[(V2, V2)], margin: f64) -> bool {
    for &sa in a {
        for &sb in b {
            if segments_touch(sa, sb, margin) {
                return true;
            }
        }
    }
    false
}

/// Labels each part path with the island it belongs to.
///
/// An island is a set of paths whose footprints touch: the outer loop of a part and
/// everything inside it, or the same for a second part on the plate. Touch is measured
/// between the drawn segments, not between bounding boxes, because a bounding box cannot
/// tell a ring from the hole it surrounds: the cabin of a boat sits inside the hull cross
/// section and is its own island, and a box test would weld the two together.
///
/// The margin is what makes the answer stable: a gap strand sits a bead away from the
/// wall it fills against and belongs with it, while two parts printed side by side are
/// millimetres apart and do not. Candidates come from a grid of `margin`-sized cells so
/// the pass stays near linear in the number of segments; the distance itself is exact.
///
/// The label is the smallest path index in the island, so it is deterministic and an
/// island first appears at its first path.
fn islands(paths: &[Path], margin: f64) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..paths.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let cell = (margin * 2.0).max(0.5);
    let key = |x: f64, y: f64| ((x / cell).floor() as i64, (y / cell).floor() as i64);
    let mut grid: std::collections::BTreeMap<(i64, i64), Vec<usize>> =
        std::collections::BTreeMap::new();
    let mut pairs: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
    let mut segs: Vec<Vec<(V2, V2)>> = Vec::with_capacity(paths.len());
    segs.extend(paths.iter().map(path_segments));
    for (i, own) in segs.iter().enumerate() {
        let mut cells: std::collections::BTreeSet<(i64, i64)> = std::collections::BTreeSet::new();
        for &(a, b) in own {
            let (x0, y0) = key(a.x.min(b.x), a.y.min(b.y));
            let (x1, y1) = key(a.x.max(b.x), a.y.max(b.y));
            for gx in x0..=x1 {
                for gy in y0..=y1 {
                    cells.insert((gx, gy));
                }
            }
        }
        for c in &cells {
            for &j in grid.get(c).map_or(&[][..], |v| v.as_slice()) {
                pairs.insert((j, i));
            }
        }
        for c in cells {
            grid.entry(c).or_default().push(i);
        }
    }
    for (j, i) in pairs {
        if paths[j].object != paths[i].object || !footprints_touch(&segs[j], &segs[i], margin) {
            continue;
        }
        let (a, b) = (root(&mut parent, j), root(&mut parent, i));
        if a != b {
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            parent[hi] = lo;
        }
    }
    (0..paths.len()).map(|i| root(&mut parent, i)).collect()
}

/// Prints a layer one island at a time, each island in rank order.
///
/// The rank-major order this replaces visits every island once per rank: the outer walls
/// of all of them, then the inner walls of all of them, and so on. Every step from one
/// island to the next is a travel that starts inside walls already printed, and no route
/// can leave a closed loop without crossing it. Island-major keeps the travels inside the
/// island being printed, where the router can take them around the walls instead, and pays
/// for the crossings that remain once per island rather than once per rank pass.
fn order_islands(
    paths: Vec<Path>,
    mut pos: V2,
    seam: Seam,
    walls: &[(V2, V2)],
    line_width: f64,
) -> (Vec<Path>, V2, f64) {
    let labels = islands(&paths, line_width * 1.5);
    let mut slots: Vec<Option<Path>> = paths.into_iter().map(Some).collect();
    let mut buckets: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (i, label) in labels.iter().enumerate() {
        buckets.entry(*label).or_default().push(i);
    }
    let mut out = Vec::with_capacity(slots.len());
    let mut travel = 0.0;
    while !buckets.is_empty() {
        let mut next: Option<(usize, f64)> = None;
        for (&label, members) in &buckets {
            let mut best = f64::INFINITY;
            for &i in members {
                let p = slots[i].as_ref().expect("an islands paths are taken once");
                let d = if p.closed {
                    nearest_entry(p, pos)
                } else {
                    p.pts[0].dist(pos).min(p.pts[p.pts.len() - 1].dist(pos))
                };
                if d < best {
                    best = d;
                }
            }
            if next.is_none_or(|(_, d)| best < d) {
                next = Some((label, best));
            }
        }
        let label = next.expect("buckets is not empty").0;
        let members = buckets.remove(&label).expect("the label was just read");
        let mut by_rank: std::collections::BTreeMap<i32, Vec<usize>> =
            std::collections::BTreeMap::new();
        for i in members {
            let rank = slots[i].as_ref().expect("taken once").rank;
            by_rank.entry(rank).or_default().push(i);
        }
        for (_, member) in by_rank {
            let group: Vec<Path> = member
                .iter()
                .map(|&i| slots[i].take().expect("taken once"))
                .collect();
            let (o, end, travelled) = order(group, pos, seam, walls);
            out.extend(o);
            pos = end;
            travel += travelled;
        }
    }
    (out, pos, travel)
}
/// Acceleration for a feature, or 0 when the profile asks for none.
///
/// A feature value wins over `default_accel`; the first layer wins over both; a
/// machine ceiling in the profile caps whatever comes out. Zero at the end means
/// nothing is emitted, which is how a profile that never mentions acceleration
/// keeps the machine's own setting.
fn base_accel(feature: Feature, cfg: &PrinterConfig, first_layer: bool) -> f64 {
    let mut own = match feature {
        Feature::Outer => cfg.outer_wall_accel,
        Feature::Inner => cfg.inner_wall_accel,
        Feature::Solid => cfg.solid_accel,
        Feature::TopSolid => cfg.top_solid_accel,
        Feature::Sparse => cfg.infill_accel,
        Feature::Support => cfg.support_accel,
        Feature::SupportInterface => cfg.support_interface_accel,
        Feature::Bridge => cfg.bridge_acceleration,
        // Negative is "not asked for", not "no control": zero is how a profile says it wants
        // the machine's own acceleration kept, so the two cannot share a sentinel.
        Feature::InternalBridge => {
            if cfg.internal_bridge_acceleration >= 0.0 {
                cfg.internal_bridge_acceleration
            } else {
                cfg.bridge_acceleration
            }
        }
        Feature::Ironing => 0.0,
        Feature::Skirt | Feature::Brim | Feature::Thin | Feature::Custom => 0.0,
    };
    if own == 0.0 && matches!(feature, Feature::Outer | Feature::Inner) {
        own = cfg.perimeter_accel;
    }
    if own == 0.0 && feature == Feature::TopSolid {
        own = cfg.solid_accel;
    }
    if own == 0.0 && matches!(feature, Feature::Solid | Feature::TopSolid) {
        own = cfg.infill_accel;
    }
    let mut accel = if own > 0.0 { own } else { cfg.default_accel };
    if first_layer && cfg.initial_layer_accel > 0.0 {
        accel = cfg.initial_layer_accel;
    }
    let ceiling = xy_ceiling(cfg.machine_max_accel_x, cfg.machine_max_accel_y);
    if ceiling > 0.0 && accel > 0.0 {
        accel = accel.min(ceiling);
    }
    accel
}

/// The acceleration a print keeps between features: the profile's own default,
/// capped by the machine ceiling, or 0 when the profile states neither.
fn print_accel(cfg: &PrinterConfig) -> f64 {
    base_accel(Feature::Skirt, cfg, false)
}

/// True when the profile states an acceleration anywhere, so this file may set one.
///
/// A file that names no limit of its own leaves the machine's alone: it has nothing to
/// hand back, and a single feature figure — a bridge's 3000 — would otherwise outlive the
/// bridge. A profile that states any figure is asking the file to manage acceleration,
/// and `default_accel` is how it says what to go back to between features.
fn manages_accel(cfg: &PrinterConfig) -> bool {
    [
        cfg.default_accel,
        cfg.perimeter_accel,
        cfg.outer_wall_accel,
        cfg.inner_wall_accel,
        cfg.solid_accel,
        cfg.top_solid_accel,
        cfg.infill_accel,
        cfg.support_accel,
        cfg.support_interface_accel,
        cfg.initial_layer_accel,
        cfg.travel_acceleration,
        cfg.bridge_acceleration,
    ]
    .iter()
    .any(|a| *a > 0.0)
}

/// The lower of two axis ceilings, with 0 meaning unset.
fn xy_ceiling(x: f64, y: f64) -> f64 {
    match (x, y) {
        (0.0, 0.0) => 0.0,
        (0.0, y) => y,
        (x, 0.0) => x,
        (x, y) => x.min(y),
    }
}

/// Movement axis a feed belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    /// X or Y, whichever is slower.
    XY,
    /// Z.
    Z,
    /// Extruder only.
    E,
}

/// Fastest feed the machine accepts, in millimetres per second; 0 means none.
fn feed_ceiling(cfg: &PrinterConfig, axis: Axis) -> f64 {
    match axis {
        Axis::XY => xy_ceiling(cfg.machine_max_feedrate_x, cfg.machine_max_feedrate_y),
        Axis::Z => cfg.machine_max_feedrate_z,
        Axis::E => cfg.machine_max_feedrate_e,
    }
}

/// Machine limit preamble, or an empty string when the profile sets none.
///
/// Klipper takes the ceiling as a g-code command and has no jerk; Marlin takes
/// `M201`/`M203`/`M205`. Emitting a command the flavour does not implement would
/// fail on the machine, so each flavour gets only its own.
fn machine_limits(cfg: &PrinterConfig) -> String {
    let mut text = String::new();
    let accel = xy_ceiling(cfg.machine_max_accel_x, cfg.machine_max_accel_y);
    let velocity = feed_ceiling(cfg, Axis::XY);
    match cfg.flavor {
        Flavor::Klipper => {
            if velocity > 0.0 && accel > 0.0 {
                let _ = writeln!(
                    text,
                    "SET_VELOCITY_LIMIT VELOCITY={velocity:.0} ACCEL={accel:.0}"
                );
            } else if velocity > 0.0 {
                let _ = writeln!(text, "SET_VELOCITY_LIMIT VELOCITY={velocity:.0}");
            } else if accel > 0.0 {
                let _ = writeln!(text, "SET_VELOCITY_LIMIT ACCEL={accel:.0}");
            }
        }
        Flavor::Marlin => {
            let accelerations = [
                ("X", cfg.machine_max_accel_x),
                ("Y", cfg.machine_max_accel_y),
                ("Z", cfg.machine_max_accel_z),
                ("E", cfg.machine_max_accel_e),
            ];
            if accelerations.iter().any(|(_, value)| *value > 0.0) {
                text.push_str("M201");
                for (name, value) in accelerations {
                    if value > 0.0 {
                        let _ = write!(text, " {name}{value:.0}");
                    }
                }
                text.push('\n');
            }
            if cfg.machine_max_accel_extruding > 0.0
                || cfg.machine_max_accel_retracting > 0.0
                || cfg.machine_max_accel_travel > 0.0
            {
                text.push_str("M204");
                if cfg.machine_max_accel_extruding > 0.0 {
                    let _ = write!(text, " P{:.0}", cfg.machine_max_accel_extruding);
                }
                if cfg.machine_max_accel_retracting > 0.0 {
                    let _ = write!(text, " R{:.0}", cfg.machine_max_accel_retracting);
                }
                if cfg.machine_max_accel_travel > 0.0 {
                    let _ = write!(text, " T{:.0}", cfg.machine_max_accel_travel);
                }
                text.push('\n');
            }
            let feeds = [
                ("X", cfg.machine_max_feedrate_x),
                ("Y", cfg.machine_max_feedrate_y),
                ("Z", cfg.machine_max_feedrate_z),
                ("E", cfg.machine_max_feedrate_e),
            ];
            if feeds.iter().any(|(_, value)| *value > 0.0) {
                text.push_str("M203");
                for (name, value) in feeds {
                    if value > 0.0 {
                        let _ = write!(text, " {name}{:.0}", value * 60.0);
                    }
                }
                text.push('\n');
            }
            let jerks = [
                ("X", cfg.machine_max_jerk_x),
                ("Y", cfg.machine_max_jerk_y),
                ("Z", cfg.machine_max_jerk_z),
                ("E", cfg.machine_max_jerk_e),
            ];
            if jerks.iter().any(|(_, value)| *value > 0.0) {
                text.push_str("M205");
                for (name, value) in jerks {
                    if value > 0.0 {
                        let _ = write!(text, " {name}{value:.1}");
                    }
                }
                text.push('\n');
            }
            if cfg.machine_max_junction_deviation > 0.0 {
                let _ = writeln!(text, "M205 J{:.3}", cfg.machine_max_junction_deviation);
            }
            if cfg.machine_min_extruding_rate > 0.0 || cfg.machine_min_travel_rate > 0.0 {
                text.push_str("M205");
                if cfg.machine_min_extruding_rate > 0.0 {
                    let _ = write!(text, " S{:.0}", cfg.machine_min_extruding_rate);
                }
                if cfg.machine_min_travel_rate > 0.0 {
                    let _ = write!(text, " T{:.0}", cfg.machine_min_travel_rate);
                }
                text.push('\n');
            }
        }
    }
    text
}

fn fan_duty(percent: f64) -> i64 {
    (percent * 2.55).round() as i64
}

/// Fan duty for a layer, in PWM counts out of 255.
///
/// Three rules, in the order a slicer applies them: nothing before the start
/// layer; full speed on a layer printed faster than `fan_below_layer_time`; a
/// linear ramp from `min_fan_speed` to `fan_speed` between the start layer and
/// `full_fan_speed_layer`, which collapses to the old instant-on behaviour when
/// the profile leaves the ramp unset.
fn fan_pwm_for(layer: usize, cfg: &PrinterConfig, layer_time: f64) -> i64 {
    if !cfg.cooling {
        return 0;
    }
    if layer == 0 && cfg.initial_layer_fan_speed >= 0.0 {
        return fan_duty(cfg.initial_layer_fan_speed);
    }
    if layer < cfg.fan_start_layer || cfg.fan_speed <= 0.0 {
        return if cfg.fan_always_on {
            let floor = if cfg.min_fan_speed > 0.0 {
                cfg.min_fan_speed
            } else {
                cfg.fan_speed
            };
            fan_duty(floor)
        } else {
            0
        };
    }
    let full = if cfg.full_fan_speed_layer > cfg.fan_start_layer {
        cfg.full_fan_speed_layer
    } else {
        cfg.fan_start_layer
    };
    let percent = if cfg.fan_below_layer_time > 0.0 && layer_time < cfg.fan_below_layer_time {
        cfg.fan_speed
    } else if full > cfg.fan_start_layer && layer < full {
        let span = (full - cfg.fan_start_layer) as f64;
        let at = (layer - cfg.fan_start_layer) as f64 / span;
        let low = if cfg.min_fan_speed > 0.0 {
            cfg.min_fan_speed
        } else {
            cfg.fan_speed
        };
        low + (cfg.fan_speed - low) * at
    } else {
        cfg.fan_speed
    };
    fan_duty(percent)
}

/// Which quarter of an overhang a path is in, `0..=3`.
///
/// Walls use the unsupported width of the current span. Other features
/// retain their path measurement. Supported moves keep feature speed and fan.
fn overhang_quarter(overhang: f64) -> Option<usize> {
    if overhang <= 0.0 {
        return None;
    }
    let quarter = (overhang * 4.0).ceil() as usize;
    Some(quarter.clamp(1, 4) - 1)
}

fn base_speed(feature: Feature, cfg: &PrinterConfig, first_layer: bool) -> f64 {
    let clamp = |speed: f64| match feed_ceiling(cfg, Axis::XY) {
        0.0 => speed,
        ceiling => speed.min(ceiling),
    };
    let top_solid = if cfg.top_solid_speed > 0.0 {
        cfg.top_solid_speed
    } else {
        cfg.solid_speed
    };
    let speed = match feature {
        Feature::Skirt => cfg.first_layer_speed,
        Feature::Brim => cfg.first_layer_speed,
        Feature::Outer => cfg.outer_wall_speed,
        Feature::Inner => cfg.inner_wall_speed,
        Feature::Thin => cfg.thin_speed,
        Feature::Solid => cfg.solid_speed,
        Feature::TopSolid => top_solid,
        Feature::Sparse => cfg.infill_speed,
        Feature::Bridge | Feature::InternalBridge => bridge_speed(feature, cfg),
        Feature::Support => cfg.support_speed,
        Feature::SupportInterface => cfg.support_interface_speed,
        Feature::Ironing => cfg.ironing_speed,
        Feature::Custom => cfg.solid_speed,
    };
    if !first_layer || feature.is_bridge() {
        return clamp(speed);
    }
    let own_first = match feature {
        Feature::Outer => {
            cfg.first_layer_outer_speed
                .max(if cfg.first_layer_perimeter_speed > 0.0 {
                    cfg.first_layer_perimeter_speed
                } else {
                    0.0
                })
        }
        Feature::Inner => {
            cfg.first_layer_inner_speed
                .max(if cfg.first_layer_perimeter_speed > 0.0 {
                    cfg.first_layer_perimeter_speed
                } else {
                    0.0
                })
        }
        Feature::Thin => cfg.first_layer_thin_speed,
        Feature::Solid => cfg.first_layer_solid_speed,
        Feature::TopSolid => cfg.first_layer_top_solid_speed,
        Feature::Sparse => cfg.first_layer_infill_speed,
        Feature::Support | Feature::SupportInterface => cfg.first_layer_support_speed,
        Feature::Skirt
        | Feature::Brim
        | Feature::Bridge
        | Feature::InternalBridge
        | Feature::Ironing
        | Feature::Custom => 0.0,
    };
    if own_first > 0.0 {
        clamp(own_first)
    } else {
        clamp(speed.min(cfg.first_layer_speed))
    }
}

/// The feature speed, replaced by the overhang ladder when the profile asks.
///
/// A zero rung means "no opinion", so a profile can set two of the four and let
/// the other two fall through to the feature speed rather than to zero.
///
/// This is the speed a profile *asks* a bead to print at. The writer may still slow the
/// move down: the volumetric-rate slope across consecutive beads, the layer-time cooling
/// rule and the over-bridge and raft limits are decided while the file is written, from
/// state that spans layers. A preview that colours by speed shows this number, so it
/// shows which beads the profile gave which speed rather than the `F` each move ends up
/// with in the file.
pub fn path_speed(feature: Feature, cfg: &PrinterConfig, first_layer: bool, overhang: f64) -> f64 {
    if cfg.dynamic_overhang_speeds && !first_layer {
        if let Some(quarter) = overhang_quarter(overhang) {
            let rung = cfg.overhang_speeds[quarter];
            if rung > 0.0 {
                return match xy_ceiling(cfg.machine_max_feedrate_x, cfg.machine_max_feedrate_y) {
                    0.0 => rung,
                    ceiling => rung.min(ceiling),
                };
            }
        }
    }
    base_speed(feature, cfg, first_layer)
}

/// Speed ceiling that belongs to the filament rather than to the printer.
///
/// Sparse infill carries two: the plain one, and the one for infill that reaches
/// into the shell. This engine anchors every infill line into the perimeter by
/// default, so the crossing ceiling is the one an infill line usually meets; with
/// the anchor switched off the plain ceiling applies.
fn filament_speed_limit(feature: Feature, cfg: &PrinterConfig) -> f64 {
    if feature != Feature::Sparse {
        return 0.0;
    }
    match (
        cfg.filament_infill_max_speed > 0.0,
        cfg.filament_infill_max_crossing_speed > 0.0,
        cfg.infill_anchor != 0.0,
    ) {
        (true, true, true) => cfg
            .filament_infill_max_speed
            .min(cfg.filament_infill_max_crossing_speed),
        (true, true, false) => cfg.filament_infill_max_speed,
        (true, false, _) => cfg.filament_infill_max_speed,
        (false, true, true) => cfg.filament_infill_max_crossing_speed,
        _ => 0.0,
    }
}

/// Bridge extrusion height: one layer, or one nozzle diameter for thick bridges.
fn bridge_height(cfg: &PrinterConfig, layer_height: f64) -> f64 {
    if cfg.thick_bridges {
        cfg.nozzle_diameter
    } else {
        layer_height
    }
}

/// The height one bridge bead is printed at.
///
/// Both kinds are nozzle-tall, because both references squash an internal bridge exactly as they
/// squash a span: measured off their own G-code, 0.1284 and 0.1256 mm3 per millimetre of an internal
/// bridge line against a layer-height bead's 0.0800 (docs/BUGS.md, B-5). This was external-only for
/// one day because the tag was wrong: it also fired on solid fill resting on a solid layer - the
/// torus's shell band, the slab bottom above a bridge, the pillar tops - where squashing is real
/// over-extrusion (+7.7 % torus, +8.2 % coupon). Once the classifier asks the layer below what it
/// actually printed, the tag lands where the references put it and the bead may follow.
fn bead_height(feature: Feature, cfg: &PrinterConfig, layer_height: f64) -> f64 {
    if feature.is_bridge() {
        bridge_height(cfg, layer_height)
    } else {
        layer_height
    }
}

fn invalid_bridge(path: &Path, reason: &'static str) -> GcodeError {
    GcodeError::InvalidBridge {
        feature: path.feature.label(),
        span: path.span,
        reason,
    }
}

/// Compare the actual five-decimal E positions. Relative moves start at zero.
fn commanded_delta(previous_e: f64, e_value: &str) -> f64 {
    let previous = if previous_e == 0.0 {
        0.0
    } else {
        format!("{previous_e:.5}")
            .parse::<f64>()
            .unwrap_or(f64::NAN)
    };
    e_value.parse::<f64>().unwrap_or(f64::NAN) - previous
}

/// Bridge flow multiplier, adjusted with the span past `bridge_span_ref`.
///
/// Sag is not linear in flow, and the sign is not obvious: an external bridge
/// that droops hangs from its own mass, so thinning the strand past a few beads
/// helps more than fattening it. Both slicers under comparison apply one flow to
/// every span, so the coefficient cannot be measured from them either; the
/// ladder coupon in `fixtures/bridge_ladder.stl` gives four spans in one print
/// for tuning it.
fn bridge_flow_scale(cfg: &PrinterConfig, span: f64) -> f64 {
    let over = (span - cfg.bridge_span_ref).max(0.0);
    cfg.bridge_flow * (1.0 + cfg.bridge_span_flow * over)
}

fn bridge_speed(feature: Feature, cfg: &PrinterConfig) -> f64 {
    if feature == Feature::InternalBridge && cfg.internal_bridge_speed >= 0.0 {
        cfg.internal_bridge_speed
    } else {
        cfg.bridge_speed
    }
}

/// Round the span target to the nearest feed unit before applying ceilings.
/// Neither the taper floor nor rounding may raise the selected class speed.
fn bridge_speed_span(path: &Path, cfg: &PrinterConfig) -> f64 {
    let base = bridge_speed(path.feature, cfg);
    let over = (path.span - cfg.bridge_span_ref).max(0.0);
    let scale = (1.0 - cfg.bridge_span_speed * over).max(0.4);
    let target = (base * scale * 60.0).round_ties_even() / 60.0;
    target.max(5.0).min(base_speed(path.feature, cfg, false))
}

fn bead_flow(path: &Path, cfg: &PrinterConfig) -> f64 {
    cfg.flow
        * if path.feature.is_bridge() {
            bridge_flow_scale(cfg, path.span)
        } else {
            path.flow
        }
}

fn widest_section(path: &Path, cfg: &PrinterConfig, height: f64) -> f64 {
    let width = path.width.iter().copied().fold(1e-6, f64::max);
    section_area(path.feature, width, bead_height(path.feature, cfg, height)) * bead_flow(path, cfg)
}

/// The first layer's adhesion skirt, as the writer prints it.
///
/// Public because a preview that draws the plan and not the file is a preview of a different print:
/// the skirt is decided by the profile (`skirt_loops`, `skirt_distance`, `min_skirt_length`) and by
/// the first layer's own outline, and both are here already. One generator means the picture and the
/// G-code cannot disagree about it.
pub fn skirt_paths(first: &PlannedLayer, tx: f64, ty: f64, cfg: &PrinterConfig) -> Vec<Path> {
    if cfg.skirt_loops == 0 {
        return Vec::new();
    }
    let mut b = Bounds::empty();
    for ring in &first.reference {
        for p in ring {
            b.add(*p);
        }
    }
    if b.is_empty() {
        return Vec::new();
    }
    let mut loops = cfg.skirt_loops;
    if cfg.min_skirt_length > 0.0 {
        let mut total = 0.0;
        let mut n = loops;
        while total < cfg.min_skirt_length && n < 200 {
            let off = cfg.skirt_distance + (n as f64 + 0.5) * cfg.line_width;
            let per = 2.0 * ((b.max.x - b.min.x) + (b.max.y - b.min.y)) + 8.0 * off;
            total += per;
            if total < cfg.min_skirt_length {
                n += 1;
            }
        }
        loops = n.max(loops);
    }
    let mut out = Vec::with_capacity(loops);
    for i in 0..loops {
        let off = cfg.skirt_distance + (i as f64 + 0.5) * cfg.line_width;
        let (x0, y0) = (b.min.x + tx - off, b.min.y + ty - off);
        let (x1, y1) = (b.max.x + tx + off, b.max.y + ty + off);
        out.push(Path {
            pts: vec![
                V2::new(x0, y0),
                V2::new(x1, y0),
                V2::new(x1, y1),
                V2::new(x0, y1),
            ],
            width: vec![cfg.line_width; 4],
            closed: true,
            feature: Feature::Skirt,
            rank: -1,
            span: 0.0,
            flow: 1.0,
            overhang: 0.0,
            hole: false,
            object: PLATE_OBJECT,
        });
    }
    out
}

fn hull(mut pts: Vec<V2>) -> Vec<V2> {
    pts.sort_by(|a, b| {
        a.x.partial_cmp(&b.x)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });
    pts.dedup_by(|a, b| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: V2, a: V2, b: V2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower: Vec<V2> = Vec::new();
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<V2> = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Raster lines inside a convex polygon, one bead wide and `step` apart.
fn grow(poly: &[V2], reach: f64) -> Vec<V2> {
    if reach <= 0.0 || poly.len() < 3 {
        return poly.to_vec();
    }
    let cx = poly.iter().map(|p| p.x).sum::<f64>() / poly.len() as f64;
    let cy = poly.iter().map(|p| p.y).sum::<f64>() / poly.len() as f64;
    poly.iter()
        .map(|p| {
            let dx = p.x - cx;
            let dy = p.y - cy;
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            V2::new(p.x + dx / len * reach, p.y + dy / len * reach)
        })
        .collect()
}

fn raster_fill(poly: &[V2], step: f64, width: f64, feature: Feature, rank: i32) -> Vec<Path> {
    if poly.len() < 3 || step <= 0.0 {
        return Vec::new();
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in poly {
        lo = lo.min(p.y);
        hi = hi.max(p.y);
    }
    let rows = ((hi - lo) / step).floor() as usize;
    let mut out = Vec::with_capacity(rows + 1);
    for row in 0..=rows {
        let y = lo + (row as f64 + 0.5) * step;
        if y > hi {
            break;
        }
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            if (a.y > y) == (b.y > y) {
                continue;
            }
            xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let start = *xs.first().unwrap_or(&0.0);
        let end = *xs.last().unwrap_or(&0.0);
        if end - start < width {
            continue;
        }
        out.push(Path {
            pts: vec![V2::new(start, y), V2::new(end, y)],
            width: vec![width; 2],
            closed: false,
            feature,
            rank,
            span: 0.0,
            flow: 1.0,
            overhang: 0.0,
            hole: false,
            object: PLATE_OBJECT,
        });
    }
    out
}

/// Room the skirt or brim takes around the part, in millimetres.
fn skirt_margin(cfg: &PrinterConfig) -> f64 {
    let skirt = if cfg.skirt_loops > 0 {
        cfg.skirt_distance + cfg.skirt_loops as f64 * cfg.line_width
    } else {
        0.0
    };
    let brim = if cfg.adhesion_brim_loops() > 0 {
        cfg.brim_gap + cfg.adhesion_brim_loops() as f64 * cfg.line_width
    } else {
        0.0
    };
    skirt.max(brim)
}

fn placement(extent: ModelExtent, cfg: &PrinterConfig) -> (f64, f64) {
    if cfg.keep_position {
        return (0.0, 0.0);
    }
    let target = if cfg.origin_center {
        (0.0, 0.0)
    } else if cfg.bed_shape.len() >= 3 {
        bed_target(extent, cfg).unwrap_or((0.5 * cfg.bed_x, 0.5 * cfg.bed_y))
    } else {
        (0.5 * cfg.bed_x, 0.5 * cfg.bed_y)
    };
    (
        target.0 - 0.5 * (extent.xy.min.x + extent.xy.max.x),
        target.1 - 0.5 * (extent.xy.min.y + extent.xy.max.y),
    )
}

/// A centre that puts the part's footprint inside a bed that is not a rectangle.
///
/// The bounding box centre is tried first because it matches what a rectangular
/// bed does, then the outline's area centroid, which is where a round or L-shaped
/// bed expects a part to sit, then a five millimetre lattice over the outline for
/// the awkward case of a part that only fits off centre.
fn bed_target(extent: ModelExtent, cfg: &PrinterConfig) -> Option<(f64, f64)> {
    let margin = skirt_margin(cfg) + 1.0;
    let hw = 0.5 * extent.xy.width() + margin;
    let hd = 0.5 * extent.xy.height() + margin;
    let fits = |target: (f64, f64)| {
        [
            (target.0 - hw, target.1 - hd),
            (target.0 + hw, target.1 - hd),
            (target.0 + hw, target.1 + hd),
            (target.0 - hw, target.1 + hd),
        ]
        .iter()
        .all(|&(x, y)| cfg.bed_contains(x, y))
    };
    let shape = &cfg.bed_shape;
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut area = 0.0;
    for i in 0..shape.len() {
        let (x0, y0) = shape[i];
        let (x1, y1) = shape[(i + 1) % shape.len()];
        let cross = x0 * y1 - x1 * y0;
        area += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    let centroid = if area.abs() > 1e-9 {
        Some((cx / (3.0 * area), cy / (3.0 * area)))
    } else {
        None
    };
    let candidates = [Some((0.5 * cfg.bed_x, 0.5 * cfg.bed_y)), centroid];
    for candidate in candidates.into_iter().flatten() {
        if fits(candidate) {
            return Some(candidate);
        }
    }
    let mut y = 0.0;
    while y <= cfg.bed_y {
        let mut x = 0.0;
        while x <= cfg.bed_x {
            if fits((x, y)) {
                return Some((x, y));
            }
            x += 2.0;
        }
        y += 2.0;
    }
    None
}

fn check_fit(extent: ModelExtent, cfg: &PrinterConfig) -> Result<(), GcodeError> {
    let margin = skirt_margin(cfg);
    let width = extent.xy.width() + 2.0 * margin;
    let depth = extent.xy.height() + 2.0 * margin;
    if width > cfg.bed_x - 2.0 || depth > cfg.bed_y - 2.0 {
        return Err(GcodeError::DoesNotFit {
            width,
            depth,
            bed_x: cfg.bed_x,
            bed_y: cfg.bed_y,
        });
    }
    if cfg.bed_shape.len() >= 3 {
        let (tx, ty) = placement(extent, cfg);
        let low = (extent.xy.min.x + tx - margin, extent.xy.min.y + ty - margin);
        let high = (extent.xy.max.x + tx + margin, extent.xy.max.y + ty + margin);
        let corners = [
            (low.0, low.1),
            (high.0, low.1),
            (high.0, high.1),
            (low.0, high.1),
        ];
        if corners.iter().any(|&(x, y)| !cfg.bed_contains(x, y)) {
            return Err(GcodeError::OutsideBedShape {
                width,
                depth,
                outline: cfg.bed_shape_summary(),
            });
        }
    }
    let height = extent.max_z - extent.min_z;
    if height > cfg.max_z {
        return Err(GcodeError::TooTall {
            height,
            max_z: cfg.max_z,
        });
    }
    Ok(())
}

struct Writer<'a> {
    cfg: &'a PrinterConfig,
    out: String,
    pos: V2,
    /// Exit before a sparse reversal, for entry and ordering decisions only.
    /// Travel, wipe and retraction always start from the real head position.
    ordering_exit: Option<V2>,
    footprints: Footprints,
    z: f64,
    e_abs: f64,
    retracted: bool,
    last_width: f64,
    last_height: f64,
    last_f: f64,
    last_feature: Option<Feature>,
    previous_feature: Option<Feature>,
    layer_fan_pwm: i64,
    fan_pwm: Option<i64>,
    accel: f64,
    /// Acceleration of the bead being written, whether or not it was emitted.
    ///
    /// The time estimate needs this even when the profile sets no acceleration
    /// command: a feature that inherits the previous feature's value must not be
    /// timed with it.
    path_accel: f64,
    /// Trapezoidal time planner for the file being written.
    time: Planner,
    wipe_start: Option<V2>,
    no_hop: bool,
    drawn: Vec<(V2, V2)>,
    /// The same walls on the grid the file is printed on, for counting crossings.
    drawn_printed: Vec<(V2, V2)>,
    /// Footprint rings of this layer's overhanging beads, which curl as they cool.
    curled: Vec<Vec<V2>>,
    rates: motion::Rates,
    /// Closed perimeter loops of the layer being written, as drawn.
    ///
    /// Travel routing needs the loops as loops: a bead to go round is a polygon,
    /// and a bag of segments cannot be walked.
    loops: Vec<route::Obstacle>,
    /// Widest bead drawn so far on this layer, in millimetres.
    ///
    /// A route clears the widest bead it might pass, because a narrow wall is not
    /// worth routing round but a wide one is a scar.
    layer_bead: f64,
    stats: GcodeStats,
    bbox_set: bool,
    labelled: bool,
    /// Name Klipper cancels each object by, indexed by the path's object number.
    ///
    /// Empty when the profile does not ask for object cancellation, which is what
    /// keeps a single-part file free of markers nothing reads.
    object_names: Vec<String>,
    /// The object the file is currently inside, if any.
    written_object: Option<u16>,
    segs: Vec<crate::thumb::Segment>,
    spiral: Option<Spiral>,
    /// True while writing the first layer of the object on top of a raft.
    over_raft: bool,
    /// Printed segments and bead widths, retained until the next layer is planned.
    layer_bridges: Vec<(V2, V2, f64)>,
    /// Every move written, for the preview (see [`crate::MovePlan`]).
    moves: MovePlan,
    /// Layer the moves being written belong to.
    layer: u32,
    /// Height the nozzle is actually at, which a Z hop changes and `z` does not.
    head_z: f64,
    /// Nozzle target in force, in degrees Celsius.
    temperature: f64,
}

struct TravelPath {
    stops: Vec<V2>,
    length: f64,
    crossings: usize,
}

/// A wall that climbs while it prints.
///
/// `z` is the height of the next vertex and `done` is how much of the loop has
/// already been laid, so the rise is spread over the path's own length rather
/// than over its point count: a long straight run must lift as much as a short
/// one cut into the same number of vertices.
struct Spiral {
    z: f64,
    from: f64,
    rise: f64,
    length: f64,
    done: f64,
}

fn file_coordinate(v: f64) -> f64 {
    format!("{v:.3}").parse().unwrap_or(v)
}

fn snap_coordinate(v: f64, res: f64) -> f64 {
    if res <= 0.0 {
        v
    } else {
        (v / res).round() * res
    }
}

impl Writer<'_> {
    /// Prints the plate's in-layer strokes that belong to the layer ending at `z`.
    ///
    /// A stroke is a real bead, not pasted text: it travels in, extrudes at its own
    /// width, height and speed, and retracts, so E, position and the time estimate all
    /// agree with the rest of the file. Its points are plate coordinates, which is why
    /// they are only quantised and never shifted by the bed placement — the caller
    /// already placed them.
    fn print_in_layer(&mut self, strokes: &[InLayerPolyline], z: f64) -> Result<(), GcodeError> {
        for stroke in strokes.iter().filter(|stroke| (stroke.z - z).abs() <= 5e-4) {
            let prefix = stroke.prefix.trim();
            if !prefix.is_empty() {
                self.out.push_str(prefix);
                self.out.push('\n');
            }
            let mut path = Path {
                pts: stroke
                    .points
                    .iter()
                    .map(|p| V2::new(self.printed(p.x), self.printed(p.y)))
                    .collect(),
                width: vec![stroke.line_width; stroke.points.len()],
                closed: false,
                feature: Feature::Custom,
                rank: 0,
                span: 0.0,
                flow: 1.0,
                overhang: 0.0,
                hole: false,
                object: 0,
            };
            self.extrude(
                &mut path,
                stroke.layer_height,
                stroke.speed,
                false,
                None,
                None,
            )?;
            self.retract();
        }
        Ok(())
    }

    /// A two-point row can cross a bridge far from either endpoint.
    fn path_over_bridge(&self, path: &Path) -> bool {
        if self.layer_bridges.is_empty()
            || !matches!(path.feature, Feature::Solid | Feature::TopSolid)
        {
            return false;
        }
        let n = path.pts.len();
        let segments = if path.closed { n } else { n.saturating_sub(1) };
        (0..segments).any(|i| {
            let j = (i + 1) % n;
            let a = self.printed_point(path.pts[i]);
            let b = self.printed_point(path.pts[j]);
            let width = (path.width[i] + path.width[j]) * 0.5;
            self.layer_bridges
                .iter()
                .any(|&(c, d, below)| route::segment_distance(a, b, c, d) < (width + below) * 0.5)
        })
    }

    fn set_fan(&mut self, pwm: i64) {
        if self.fan_pwm != Some(pwm) {
            let _ = writeln!(self.out, "M106 S{pwm}");
            self.fan_pwm = Some(pwm);
        }
    }

    /// Resolve each path against the layer, never against the preceding override.
    fn path_fan_pwm(&self, path: &Path, air: f64) -> i64 {
        let cfg = self.cfg;
        if !cfg.cooling {
            return 0;
        }
        let fixed = match path.feature {
            Feature::InternalBridge => cfg.internal_bridge_fan_speed,
            Feature::SupportInterface => cfg.support_interface_fan_speed,
            Feature::Ironing => cfg.ironing_fan_speed,
            _ => -1.0,
        };
        if fixed >= 0.0 {
            return fan_duty(fixed);
        }
        let bridge = path.feature.is_bridge();
        if cfg.dynamic_fan_speeds && (!bridge || cfg.enable_overhang_bridge_fan) {
            if let Some(quarter) = overhang_quarter(air) {
                return fan_duty(cfg.overhang_fan_speeds[quarter]);
            }
        }
        if bridge {
            fan_duty(cfg.bridge_fan_speed)
        } else {
            self.layer_fan_pwm
        }
    }

    fn restore_accel(&mut self) {
        let base = print_accel(self.cfg);
        if base > 0.0 && self.accel > 0.0 {
            self.set_accel(base);
        }
    }

    fn restore_limits(&mut self) {
        self.set_fan(self.layer_fan_pwm);
        self.restore_accel();
    }

    /// Switches the machine to `accel` mm/s^2, or leaves it alone at 0.
    ///
    /// Each flavour states the same change its own way: Klipper takes
    /// `SET_VELOCITY_LIMIT ACCEL=`, Marlin takes `M204 S`. A profile that states no
    /// acceleration at all gets no commands, per [`manages_accel`].
    fn apply_accel(&mut self, accel: f64) {
        if accel <= 0.0 || !manages_accel(self.cfg) {
            return;
        }
        self.set_accel(accel);
    }

    /// Tells the machine its acceleration, once, when the figure changes.
    ///
    /// `self.accel` is what the machine was last told, so a restore to the figure the
    /// file already set on the previous feature writes nothing.
    fn set_accel(&mut self, accel: f64) {
        if (accel - self.accel).abs() < 1.0 {
            return;
        }
        match self.cfg.flavor {
            Flavor::Klipper => {
                let _ = writeln!(self.out, "SET_VELOCITY_LIMIT ACCEL={accel:.0}");
            }
            Flavor::Marlin => {
                let _ = writeln!(self.out, "M204 S{accel:.0}");
            }
        }
        self.accel = accel;
    }

    /// Sends one move to the time planner and mirrors its running total.
    fn timed_move(&mut self, m: TimedMove) {
        self.time.push(m);
        self.stats.est_seconds = self.time.seconds();
    }

    /// Tells the planner the machine comes to rest.
    fn timed_stop(&mut self) {
        self.time.stop();
        self.stats.est_seconds = self.time.seconds();
    }

    /// Adds time the planner cannot model.
    fn timed_add(&mut self, seconds: f64) {
        self.time.add(seconds);
        self.stats.est_seconds = self.time.seconds();
    }

    /// Rounds a coordinate to the profile's resolution grid.
    /// A coordinate as the file carries it.
    ///
    /// `snap` quantises to the machine's resolution and the writer prints three
    /// decimals of that, so anything which has to agree with a reader of the file --
    /// the walls a travel is tested against, and the end points of that travel --
    /// has to sit on the printed grid. Off it, a near-tangent crossing comes out
    /// differently on the two sides of the same file.
    fn printed(&self, v: f64) -> f64 {
        file_coordinate(self.snap(v))
    }

    fn printed_point(&self, p: V2) -> V2 {
        V2::new(self.printed(p.x), self.printed(p.y))
    }

    fn snap(&self, v: f64) -> f64 {
        snap_coordinate(v, self.cfg.gcode_resolution)
    }

    /// Writes a `;` comment when the profile asks for comments.
    /// Closes the last object's block, so every `START` has its `END`.
    fn close_object(&mut self) {
        if let Some(object) = self.written_object.take() {
            if let Some(name) = self.object_names.get(usize::from(object)) {
                let _ = writeln!(self.out, "EXCLUDE_OBJECT_END NAME={name}");
            }
        }
    }

    /// Opens or closes a Klipper object block as the object being printed changes.
    ///
    /// Cancelling one part of a plate means skipping every move between its `START`
    /// and its `END`, so the block has to be a contiguous run of its own paths. The
    /// boundary is written after the travel that arrives at the path, which leaves
    /// the inter-object travel inside the block being left: cancelling a part
    /// should also skip the trip it was going to make.
    fn object_boundary(&mut self, object: u16) {
        if self.object_names.is_empty() {
            return;
        }
        let wanted = if object == PLATE_OBJECT {
            None
        } else {
            Some(object)
        };
        if self.written_object == wanted {
            return;
        }
        if let Some(previous) = self.written_object {
            if let Some(name) = self.object_names.get(usize::from(previous)) {
                let _ = writeln!(self.out, "EXCLUDE_OBJECT_END NAME={name}");
            }
        }
        if let Some(next) = wanted {
            if let Some(name) = self.object_names.get(usize::from(next)).cloned() {
                if !self.labelled {
                    if self.cfg.label_objects {
                        let _ = writeln!(self.out, ";OBJECT:{name}");
                    }
                    self.labelled = true;
                }
                let _ = writeln!(self.out, "EXCLUDE_OBJECT_START NAME={name}");
            }
        }
        self.written_object = wanted;
    }

    fn comment(&mut self, text: &str) {
        if self.cfg.gcode_comments {
            self.out.push_str(text);
            self.out.push('\n');
        }
    }

    fn touch(&mut self, p: V2) {
        if !self.bbox_set {
            self.stats.bbox_min = p;
            self.stats.bbox_max = p;
            self.bbox_set = true;
        } else {
            self.stats.bbox_min.x = self.stats.bbox_min.x.min(p.x);
            self.stats.bbox_min.y = self.stats.bbox_min.y.min(p.y);
            self.stats.bbox_max.x = self.stats.bbox_max.x.max(p.x);
            self.stats.bbox_max.y = self.stats.bbox_max.y.max(p.y);
        }
    }

    /// Appends one move to the preview's list.
    ///
    /// Called where the move is written, not where it is planned: the fan duty, the
    /// speed and the temperature are the ones in force at this point in the file, and
    /// that is what the preview must colour by.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        start: V2,
        end: V2,
        z0: f64,
        z1: f64,
        kind: MoveKind,
        feature: Option<Feature>,
        width: f64,
        speed: f64,
        flow: f64,
    ) {
        self.moves.moves.push(PlannedMove {
            start: [start.x, start.y, z0],
            end: [end.x, end.y, z1],
            kind,
            feature,
            width_start: width,
            width_end: width,
            speed,
            flow,
            fan: self.fan_pwm.unwrap_or(0) as f64 * 100.0 / 255.0,
            temperature: self.temperature,
            layer: self.layer,
            tool: 0,
            filament: 0,
        });
    }

    fn e_move(&mut self, delta: f64, speed: f64) {
        let delta = if self.cfg.volumetric_e {
            delta * self.cfg.filament_area()
        } else {
            delta
        };
        let speed = match feed_ceiling(self.cfg, Axis::E) {
            0.0 => speed,
            ceiling => speed.min(ceiling),
        };
        if self.cfg.relative_e {
            let _ = writeln!(self.out, "G1 E{:.5} F{:.0}", delta, speed * 60.0);
        } else {
            self.e_abs += delta;
            let _ = writeln!(self.out, "G1 E{:.5} F{:.0}", self.e_abs, speed * 60.0);
        }
        self.last_f = (speed * 60.0).round_ties_even();
    }

    fn retract(&mut self) {
        if self.cfg.firmware_retraction {
            if !self.retracted {
                self.out.push_str("G10\n");
                self.retracted = true;
                self.stats.retractions += 1;
                self.timed_stop();
                self.timed_add(self.cfg.retract_len / self.cfg.retract_speed);
                self.record(
                    self.pos,
                    self.pos,
                    self.z,
                    self.z,
                    MoveKind::Retract,
                    None,
                    0.0,
                    self.cfg.retract_speed,
                    0.0,
                );
            }
            return;
        }
        if self.cfg.retract_len > 0.0 && !self.retracted {
            self.e_move(-self.cfg.retract_len, self.cfg.retract_speed);
            self.retracted = true;
            self.stats.retractions += 1;
            self.timed_stop();
            self.timed_add(self.cfg.retract_len / self.cfg.retract_speed);
            self.record(
                self.pos,
                self.pos,
                self.z,
                self.z,
                MoveKind::Retract,
                None,
                0.0,
                self.cfg.retract_speed,
                0.0,
            );
        }
    }

    fn unretract(&mut self) {
        if self.cfg.firmware_retraction {
            if self.retracted {
                self.out.push_str("G11\n");
                self.retracted = false;
                let distance = self.cfg.retract_len + self.cfg.retract_restart_extra;
                self.timed_stop();
                self.timed_add(distance / self.cfg.retract_speed);
                self.record(
                    self.pos,
                    self.pos,
                    self.z,
                    self.z,
                    MoveKind::Unretract,
                    None,
                    0.0,
                    self.cfg.retract_speed,
                    0.0,
                );
            }
            return;
        }
        if self.retracted {
            let speed = if self.cfg.deretract_speed > 0.0 {
                self.cfg.deretract_speed
            } else {
                self.cfg.retract_speed
            };
            let distance = self.cfg.retract_len + self.cfg.retract_restart_extra;
            self.e_move(distance, speed);
            self.retracted = false;
            self.timed_stop();
            self.timed_add(distance / speed);
            self.record(
                self.pos,
                self.pos,
                self.z,
                self.z,
                MoveKind::Unretract,
                None,
                0.0,
                speed,
                0.0,
            );
        }
    }

    /// Retrace at most the final straight bead on this layer, never its extension.
    fn wipe(&mut self) {
        if !self.cfg.wipe || self.cfg.wipe_distance <= 0.0 || self.no_hop {
            return;
        }
        let Some(start) = self.wipe_start.take() else {
            return;
        };
        let from = self.pos;
        let back = start - from;
        let length = back.len();
        if length < 0.001 {
            return;
        }
        let target = from + back * (self.cfg.wipe_distance / length).min(1.0);
        let to = V2::new(self.snap(target.x), self.snap(target.y));
        let distance = from.dist(to);
        if distance < 0.001
            || distance > self.cfg.wipe_distance + 0.001
            || hfw_kernel::seg_closest(to, from, start).0 > 0.001
        {
            return;
        }
        let speed = match feed_ceiling(self.cfg, Axis::XY) {
            0.0 => self.cfg.travel_speed,
            ceiling => self.cfg.travel_speed.min(ceiling),
        };
        let _ = writeln!(
            self.out,
            ";WIPE\nG1 X{:.3} Y{:.3} F{:.0}",
            to.x,
            to.y,
            speed * 60.0
        );
        self.last_f = (speed * 60.0).round_ties_even();
        self.stats.travel_mm += distance;
        self.record(
            from,
            to,
            self.z,
            self.z,
            MoveKind::Wipe,
            None,
            0.0,
            speed,
            0.0,
        );
        self.timed_stop();
        self.timed_add(distance / speed);
        self.pos = to;
    }

    fn z_speed(&self) -> f64 {
        let own = if self.cfg.travel_speed_z > 0.0 {
            self.cfg.travel_speed_z
        } else {
            10.0
        };
        match feed_ceiling(self.cfg, Axis::Z) {
            0.0 => own,
            ceiling => own.min(ceiling),
        }
    }

    fn z_move(&mut self, z: f64) {
        let feed = self.z_speed();
        let _ = writeln!(self.out, "G1 Z{:.3} F{:.0}", z, feed * 60.0);
        self.last_f = (feed * 60.0).round_ties_even();
        let rise = (z - self.head_z).abs();
        if rise > 1e-9 {
            self.record(
                self.pos,
                self.pos,
                self.head_z,
                z,
                MoveKind::Travel,
                None,
                0.0,
                feed,
                0.0,
            );
            self.timed_stop();
            self.timed_add(rise / feed);
        }
        self.head_z = z;
    }

    fn travel_route(&self, from: V2, to: V2) -> Option<route::Route> {
        let curled_obstacles: Vec<route::Obstacle>;
        let obstacles: &[route::Obstacle] =
            if self.cfg.avoid_crossing_curled_overhangs && !self.curled.is_empty() {
                curled_obstacles = self
                    .loops
                    .iter()
                    .cloned()
                    .chain(
                        self.curled
                            .iter()
                            .map(|ring| route::Obstacle::new(ring.clone())),
                    )
                    .collect();
                &curled_obstacles
            } else {
                &self.loops
            };
        let avoids = self.cfg.avoid_crossing_perimeters || self.cfg.avoid_crossing_curled_overhangs;
        if avoids && !obstacles.is_empty() {
            route::detour(
                from,
                to,
                obstacles,
                self.layer_bead,
                self.cfg.avoid_crossing_perimeters_max_detour,
            )
        } else {
            None
        }
    }

    /// Count the legs that will actually be printed. A detour only knows
    /// about nearby closed loops, not every printed perimeter segment.
    fn travel_path(&self, to: V2) -> TravelPath {
        let detour = self.travel_route(self.pos, to);
        let length = detour
            .as_ref()
            .map_or_else(|| self.pos.dist(to), |r| r.length);
        let mut stops = detour.map(|r| r.via).unwrap_or_default();
        for p in &mut stops {
            *p = V2::new(self.snap(p.x), self.snap(p.y));
        }
        stops.push(to);
        let mut prev = self.printed_point(self.pos);
        let mut crossings = 0;
        for &point in &stops {
            let next = self.printed_point(point);
            if crosses(prev, next, &self.drawn_printed) {
                crossings += 1;
            }
            prev = next;
        }
        TravelPath {
            stops,
            length,
            crossings,
        }
    }

    /// A ramp lands on the final XY leg, never in a second move at the destination.
    fn travel_leg(&mut self, to: V2, land: bool, speed: f64, accel: f64) {
        let from = self.pos;
        let z = if land { self.z } else { self.head_z };
        let dz = z - self.head_z;
        let len = from.dist(to).hypot(dz);
        if len < 1e-9 {
            return;
        }
        let feed = if land {
            let drop = (file_coordinate(z) - file_coordinate(self.head_z)).abs();
            let xy = self.printed_point(from).dist(self.printed_point(to));
            let mut descent = speed * 0.5;
            if drop > 0. {
                descent = descent.min(self.z_speed() * xy.hypot(drop) / drop);
            }
            let feed = (descent * 60.).floor().max(1.);
            let _ = writeln!(
                self.out,
                "G1 X{:.3} Y{:.3} Z{:.3} F{feed:.0}",
                to.x, to.y, z
            );
            feed
        } else {
            let feed = (speed * 60.).round_ties_even();
            let _ = writeln!(self.out, "G0 X{:.3} Y{:.3} F{feed:.0}", to.x, to.y);
            feed
        };
        self.last_f = feed;
        self.record(
            from,
            to,
            self.head_z,
            z,
            MoveKind::Travel,
            None,
            0.,
            feed / 60.,
            0.,
        );
        self.timed_move(TimedMove {
            len,
            cruise: feed / 60.,
            accel,
            dir: [(to.x - from.x) / len, (to.y - from.y) / len, dz / len],
        });
        self.head_z = z;
        self.pos = to;
    }

    fn travel(&mut self, to: V2, threshold: f64) {
        let to = V2::new(self.snap(to.x), self.snap(to.y));
        let from = self.pos;
        if from.dist(to) < 1e-9 {
            self.no_hop = false;
            return;
        }
        let mut path = self.travel_path(to);
        let over_curl = self.cfg.travel_lift_before_obstacle
            && self.curled.iter().any(|ring| ring_crosses(from, to, ring));
        let long = path.length > threshold || over_curl;
        let may_retract = !self.cfg.only_retract_when_crossing_perimeters || path.crossings > 0;
        if long && may_retract {
            if self.cfg.retract_before_wipe > 0.0 {
                self.retract();
                self.wipe();
            } else {
                self.wipe();
                self.retract();
            }
        }
        if self.pos.dist(from) > 1e-9 {
            path = self.travel_path(to);
        }
        let d = self.pos.dist(to);
        if d < 1e-9 {
            self.no_hop = false;
            return;
        }
        self.stats.travel_crossings += path.crossings;
        let travel_accel = if d < 1.0 && self.cfg.travel_short_distance_acceleration > 0.0 {
            self.cfg.travel_short_distance_acceleration
        } else {
            self.cfg.travel_acceleration
        };
        let kept_accel = self.accel;
        if travel_accel > 0.0 && !self.no_hop {
            self.apply_accel(travel_accel);
        }
        let mut lift = self.cfg.z_hop;
        if self.cfg.travel_max_lift > 0.0 {
            lift = lift.min(self.cfg.travel_max_lift);
        }
        let above_ok = self.cfg.retract_lift_above <= 0.0 || self.z <= self.cfg.retract_lift_above;
        let below_ok = self.cfg.retract_lift_below <= 0.0 || self.z >= self.cfg.retract_lift_below;
        let ramp = self.cfg.travel_ramping_lift && self.cfg.travel_slope > 0.0;
        let hop = long && lift > 0.0 && !self.no_hop && above_ok && below_ok;
        if hop {
            if ramp {
                lift = lift.min(d / self.cfg.travel_slope);
            }
            self.z_move(self.z + lift);
        }
        let travel_speed = match feed_ceiling(self.cfg, Axis::XY) {
            0.0 => self.cfg.travel_speed,
            ceiling => self.cfg.travel_speed.min(ceiling),
        };
        let last = path.stops.len() - 1;
        for (i, point) in path.stops.into_iter().enumerate() {
            self.travel_leg(point, hop && ramp && i == last, travel_speed, travel_accel);
        }
        if travel_accel > 0.0 && !self.no_hop {
            if kept_accel > 0.0 {
                self.apply_accel(kept_accel);
            } else {
                self.restore_accel();
            }
        }
        if hop && !ramp {
            self.z_move(self.z);
        }
        self.no_hop = false;
        self.stats.travel_mm += path.length;
        self.timed_stop();
    }

    /// Moves a path's entry so the travel into it does not cut a printed perimeter.
    ///
    /// A closed loop is left alone unless the profile lets its start move: an aligned
    /// or rear seam is the whole point of choosing one, and rotating the loop to save a
    /// travel would put the seam back where it was before, one layer at a time. Travel
    /// around a printed wall is routed instead, which costs distance and no seam.
    fn enter(&mut self, path: &mut Path, next: Option<V2>) {
        if !self.cfg.avoid_crossing_perimeters || self.drawn.is_empty() {
            return;
        }
        if path.closed && self.cfg.seam != Seam::Nearest {
            return;
        }
        let cap = self.cfg.avoid_crossing_perimeters_max_detour;
        let from = self.ordering_exit.unwrap_or(self.pos);
        if let Some((at, reverse)) = choose_entry(path, from, &self.drawn, cap, next) {
            if reverse {
                path.pts.reverse();
                path.width.reverse();
            } else if at > 0 {
                path.pts.rotate_left(at);
                path.width.rotate_left(at);
            }
        }
    }

    fn extrude(
        &mut self,
        path: &mut Path,
        height: f64,
        speed: f64,
        first_layer: bool,
        next: Option<V2>,
        local: Option<(&hfw_kernel::RegionIndex, &[f64; 5])>,
    ) -> Result<(), GcodeError> {
        self.enter(path, next);
        self.ordering_exit = None;
        let is_infill = |f: Option<Feature>| {
            matches!(
                f,
                Some(Feature::Solid)
                    | Some(Feature::Sparse)
                    | Some(Feature::Bridge)
                    | Some(Feature::InternalBridge)
            )
        };
        let threshold = if is_infill(self.previous_feature) && is_infill(Some(path.feature)) {
            self.cfg.infill_retract_min_travel
        } else {
            self.cfg.retract_min_travel
        };
        if is_perimeter(path.feature) {
            for width in &path.width {
                if *width > self.layer_bead {
                    self.layer_bead = *width;
                }
            }
        }
        self.object_boundary(path.object);
        self.previous_feature = Some(path.feature);
        if self.last_feature != Some(path.feature) {
            // Always written: the preview colours the file by these names, and a
            // profile that turns verbatim comments off is asking for fewer
            // `;WIDTH:`/`;HEIGHT:` lines, not for a file whose line types are
            // unreadable. Both reference slicers emit `;TYPE:` regardless.
            let _ = writeln!(self.out, ";TYPE:{}", path.feature.label());
            let accel = if self.over_raft && self.cfg.first_layer_acceleration_over_raft > 0.0 {
                self.cfg.first_layer_acceleration_over_raft
            } else {
                base_accel(path.feature, self.cfg, first_layer)
            };
            self.apply_accel(accel);
            self.path_accel = accel;
            self.last_feature = Some(path.feature);
        }
        let height = bead_height(path.feature, self.cfg, height);
        let flow = bead_flow(path, self.cfg);
        let scarfed = scarf(path, self.cfg, self.z);
        let opened = match (&scarfed, path.closed, self.cfg.seam_gap) {
            (None, true, gap) if gap > 0.0 => open_by_gap(&path.pts, &path.width, gap),
            _ => None,
        };
        let (mut pts, mut widths, mut ramp, closed) = match (scarfed, opened) {
            (Some(s), _) => (s.pts, s.width, s.flow, true),
            (None, Some((p, wd))) => {
                let n = p.len();
                (p, wd, vec![1.0; n], false)
            }
            (None, None) => {
                let n = path.pts.len();
                (
                    path.pts.clone(),
                    path.width.clone(),
                    vec![1.0; n],
                    path.closed,
                )
            }
        };
        if closed && self.cfg.clockwise && hfw_kernel::ring_signed_area(&pts) > 0.0 {
            pts.reverse();
            widths.reverse();
            ramp.reverse();
        }
        for p in pts.iter_mut() {
            p.x = self.snap(p.x);
            p.y = self.snap(p.y);
        }
        let n = pts.len();
        if n < 2 {
            return Ok(());
        }
        if !first_layer
            && path.feature == Feature::Sparse
            && !path.closed
            && n == 2
            && self
                .footprints
                .prefer_end(pts[0], pts[1], 0.5 * (widths[0] + widths[1]))
        {
            self.ordering_exit = Some(pts[1]);
            pts.reverse();
            widths.reverse();
            ramp.reverse();
        }
        let shares = if let Some((below, _)) = local {
            let mut bead = Scarved {
                pts,
                width: widths,
                flow: ramp,
            };
            let shares = overhang::split(below, &mut bead, closed, self.cfg.gcode_resolution);
            pts = bead.pts;
            widths = bead.width;
            ramp = bead.flow;
            shares
        } else {
            Vec::new()
        };
        let n = pts.len();
        let initial = shares.first().copied().unwrap_or(path.overhang);
        self.set_fan(self.path_fan_pwm(path, initial));
        self.travel(pts[0], threshold);
        self.unretract();
        self.wipe_start = None;
        if path.closed && is_perimeter(path.feature) {
            self.record(
                pts[0],
                pts[0],
                self.z,
                self.z,
                MoveKind::Seam,
                None,
                0.0,
                0.0,
                0.0,
            );
        }
        let segments = if closed { n } else { n - 1 };
        if is_perimeter(path.feature) {
            for i in 0..segments {
                self.drawn.push((pts[i], pts[(i + 1) % n]));
            }
            if closed && n >= 3 {
                self.loops.push(route::Obstacle::new(pts.clone()));
            }
        }
        let area = self.cfg.filament_area();
        let arcs = self.cfg.arc_fitting
            && shares.iter().all(|&air| air == initial)
            && is_perimeter(path.feature)
            && self.spiral.is_none()
            && ramp.iter().all(|f| (f - 1.0).abs() < 1e-9);
        if let Some(spiral) = self.spiral.as_mut() {
            spiral.done = 0.0;
            spiral.length = (0..segments)
                .map(|i| pts[i].dist(pts[(i + 1) % n]))
                .sum::<f64>()
                .max(1e-9);
            spiral.z = spiral.from;
        }
        let runs = if arcs {
            fit_runs(&pts, closed, self.cfg.arc_fitting_tolerance)
        } else {
            (0..segments).map(|i| Run::Line { end: i + 1 }).collect()
        };
        for run in runs {
            let (from, to, len, arc) = match run {
                Run::Line { end } => {
                    let front = pts[(end - 1) % n];
                    let back = pts[end % n];
                    (end - 1, end, front.dist(back), None)
                }
                Run::Arc {
                    start,
                    end,
                    centre,
                    clockwise,
                    length,
                } => (start, end, length, Some((centre, clockwise))),
            };
            if len < 1e-4 {
                continue;
            }
            let speed = if let Some((_, speeds)) = local {
                let air = shares[from];
                self.set_fan(self.path_fan_pwm(path, air));
                speed.min(speeds[overhang::rung(air)]).min(path_speed(
                    path.feature,
                    self.cfg,
                    first_layer,
                    air,
                ))
            } else {
                speed
            };
            let b = pts[to % n];
            let start = self.printed_point(self.pos);
            let end = self.printed_point(b);
            if is_perimeter(path.feature) && start.dist(end) > 1e-6 {
                self.drawn_printed.push((start, end));
            }
            let direction = (b - pts[(to - 1) % n]).norm();
            let width = match arc {
                Some(_) => {
                    let mut sum = 0.0;
                    for k in from..=to {
                        sum += widths[k % n];
                    }
                    sum / (to - from + 1) as f64
                }
                None => 0.5 * (widths[from % n] + widths[to % n]),
            };
            let mut taper = 0.0;
            for k in from..=to {
                taper += ramp[k % n];
            }
            taper /= (to - from + 1) as f64;
            let width = width * taper;
            if flow > 0.0 {
                for k in from..to {
                    self.footprints.add(pts[k % n], pts[(k + 1) % n], width);
                }
            }
            let section = section_area(path.feature, width, height) * flow;
            let volume = len * section;
            let delta = if self.cfg.volumetric_e {
                volume
            } else {
                volume / area
            };
            if !self.cfg.thumbnails.is_empty() {
                self.segs.push(crate::thumb::Segment {
                    from: (pts[from % n].x, pts[from % n].y),
                    to: (b.x, b.y),
                    width,
                });
            }
            if (width - self.last_width).abs() > 0.02 {
                let note = format!(";WIDTH:{width:.3}");
                self.comment(&note);
                self.last_width = width;
            }
            // A bridge bead is one nozzle diameter tall while the layer is one layer height, and
            // the layer header's `;HEIGHT:` states the layer. Both references put `;HEIGHT:0.4` on
            // the bridge lines themselves, so a reader that multiplies the two comments gets the
            // deposited bead rather than twice or half of it (DECISION-29).
            if (height - self.last_height).abs() >= 1e-3 {
                let note = format!(";HEIGHT:{height:.3}");
                self.comment(&note);
                self.last_height = height;
            }
            let previous_e = self.e_abs;
            let e_value = if self.cfg.relative_e {
                format!("{delta:.5}")
            } else {
                self.e_abs += delta;
                format!("{:.5}", self.e_abs)
            };
            let commanded = commanded_delta(previous_e, &e_value);
            if path.feature.is_bridge() && (!commanded.is_finite() || commanded <= 0.0) {
                return Err(invalid_bridge(
                    path,
                    "extrusion must increase after rounding; check bridge_span_flow",
                ));
            }
            let distance = match arc {
                Some((centre, clockwise)) => {
                    let offset = self.printed_point(centre - pts[from % n]);
                    crate::verify::arc_length(
                        start.x, start.y, end.x, end.y, offset.x, offset.y, clockwise,
                    )
                    .unwrap_or(len)
                }
                None => start.dist(end),
            };
            let commanded_volume = if self.cfg.volumetric_e {
                commanded
            } else {
                commanded * area
            };
            let actual_section = if distance > 0.0 && commanded_volume > 0.0 {
                commanded_volume / distance
            } else {
                section
            };
            let ramp_distance = distance.min(len);
            let feed = self
                .rates
                .feed(self.cfg, speed, actual_section, ramp_distance);
            if !feed.is_finite() || feed <= 0.0 {
                if path.feature.is_bridge() {
                    return Err(invalid_bridge(
                        path,
                        "feed must be finite and positive after rounding",
                    ));
                }
                return Err(GcodeError::InvalidFeed {
                    feature: path.feature.label(),
                });
            }
            if path.feature.is_bridge() && self.cfg.over_bridge_speed > 0.0 {
                self.layer_bridges.push((start, end, width));
            }
            let f_part = if feed != self.last_f {
                format!(" F{feed}")
            } else {
                String::new()
            };
            let speed = feed / 60.0;
            let spiral_z = self.spiral.as_mut().map(|spiral| {
                spiral.done += len;
                let frac = (spiral.done / spiral.length).clamp(0.0, 1.0);
                spiral.z = spiral.from + spiral.rise * frac;
                spiral.z
            });
            let z_end = spiral_z.unwrap_or(self.z);
            self.record(
                pts[from % n],
                b,
                self.head_z,
                z_end,
                MoveKind::Extrude,
                Some(path.feature),
                width,
                speed,
                if self.cfg.max_volumetric_rate_slope_positive > 0.0
                    || self.cfg.max_volumetric_rate_slope_negative > 0.0
                {
                    actual_section * speed
                } else {
                    section * speed
                },
            );
            self.head_z = z_end;
            match arc {
                Some((centre, clockwise)) => {
                    let origin = pts[from % n];
                    let code = if clockwise { "G2" } else { "G3" };
                    let _ = writeln!(
                        self.out,
                        "{code} X{:.3} Y{:.3} I{:.3} J{:.3} E{e_value}{f_part}",
                        self.snap(b.x),
                        self.snap(b.y),
                        self.snap(centre.x - origin.x),
                        self.snap(centre.y - origin.y)
                    );
                }
                None => {
                    let b_x = self.snap(b.x);
                    let b_y = self.snap(b.y);
                    match spiral_z {
                        Some(z) => {
                            let _ = writeln!(
                                self.out,
                                "G1 X{b_x:.3} Y{b_y:.3} Z{z:.3} E{e_value}{f_part}"
                            );
                        }
                        None => {
                            let _ = writeln!(self.out, "G1 X{b_x:.3} Y{b_y:.3} E{e_value}{f_part}");
                        }
                    }
                }
            }
            self.last_f = feed;
            self.pos = b;
            self.wipe_start =
                (arc.is_none() && spiral_z.is_none() && delta >= 0.00001).then_some(pts[from % n]);
            for k in from..=to {
                self.touch(pts[k % n]);
            }
            self.stats.volume_mm3 += volume;
            self.timed_move(TimedMove {
                len,
                cruise: speed,
                accel: self.path_accel,
                dir: [direction.x, direction.y, 0.0],
            });
        }
        if let Some(spiral) = self.spiral.take() {
            self.z = spiral.from + spiral.rise;
        }
        Ok(())
    }
}

/// The centre of one object's printed footprint, in machine coordinates.
///
/// Klipper draws the cancelled object's marker at this point, so it has to be the
/// object's own middle rather than the plate's -- two parts at opposite corners of
/// a bed would otherwise share a marker.
fn object_centre(layers: &[PlannedLayer], object: u16, tx: f64, ty: f64) -> Option<(f64, f64)> {
    let mut low = V2::new(f64::INFINITY, f64::INFINITY);
    let mut high = V2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut seen = false;
    for layer in layers {
        for path in &layer.paths {
            if path.object != object {
                continue;
            }
            for point in &path.pts {
                low = V2::new(low.x.min(point.x), low.y.min(point.y));
                high = V2::new(high.x.max(point.x), high.y.max(point.y));
                seen = true;
            }
        }
    }
    if !seen {
        return None;
    }
    Some((0.5 * (low.x + high.x) + tx, 0.5 * (low.y + high.y) + ty))
}

/// One name per object, indexed by the object number a path carries.
///
/// Klipper cancels an object by the name in its `EXCLUDE_OBJECT_*` commands, so the
/// name has to be unique on the plate and legal as a Klipper object name: letters,
/// digits, `_` and `-`. A single part keeps the name the caller gave it; a plate
/// numbers its parts under that name, so a file sliced from one model still reads
/// `MY_PART_2` for the second copy of it rather than `OBJECT_2`.
fn object_names(layers: &[PlannedLayer], cfg: &PrinterConfig, stem: Option<&str>) -> Vec<String> {
    if !cfg.exclude_object {
        return Vec::new();
    }
    let stem = stem.map(sanitise).unwrap_or_else(|| "HFW_MODEL".to_owned());
    let mut highest = 0u16;
    for layer in layers {
        for path in &layer.paths {
            if path.object != PLATE_OBJECT {
                highest = highest.max(path.object);
            }
        }
    }
    let count = usize::from(highest) + 1;
    (0..count)
        .map(|index| {
            if count == 1 {
                stem.clone()
            } else {
                format!("{}_{}", stem, index + 1)
            }
        })
        .collect()
}

/// Emits a complete G-code file for a planned job.
///
/// `object_name` names the part the file prints: a single part is cancelled by that
/// name, and the parts of a plate are numbered under it, both only when the profile
/// enables `EXCLUDE_OBJECT_DEFINE`.
pub fn generate(
    layers: &[PlannedLayer],
    cfg: &PrinterConfig,
    object_name: Option<&str>,
) -> Result<Gcode, GcodeError> {
    generate_with_paint(layers, cfg, object_name, &[])
}

/// Writes G-code, honouring painted seam facets per object.
///
/// `seam_paint` is indexed by the object label a path carries, so the entry for an
/// unpainted part is empty and the entry order matches the plate's object order.
pub fn generate_with_paint(
    layers: &[PlannedLayer],
    cfg: &PrinterConfig,
    object_name: Option<&str>,
    seam_paint: &[SeamPaint],
) -> Result<Gcode, GcodeError> {
    generate_with_extras(
        layers,
        cfg,
        object_name,
        &Extras {
            seam_paint,
            ..Extras::default()
        },
    )
}

/// Writes G-code, honouring painted seam facets and the plate's timeline markers.
///
/// `markers` are the commands the plate runs at a height — a custom G-code line, a
/// pause, a colour change. They are written at the first layer whose span reaches
/// their Z, which is also where the profile's own pause and colour-change heights
/// fire, and the two lists are merged so a marker the user placed and one the
/// profile asked for cannot come out in different orders.
pub fn generate_with_markers(
    layers: &[PlannedLayer],
    cfg: &PrinterConfig,
    object_name: Option<&str>,
    seam_paint: &[SeamPaint],
    markers: &[Marker],
) -> Result<Gcode, GcodeError> {
    generate_with_extras(
        layers,
        cfg,
        object_name,
        &Extras {
            seam_paint,
            markers,
            ..Extras::default()
        },
    )
}

/// What a plate adds to the plan before it becomes a file.
///
/// All three are the plate's own data rather than the profile's: paint says where a
/// seam belongs, markers say what runs at a height, and in-layer strokes say what the
/// plate prints that the model does not describe. Empty is a plate with none of them,
/// which is what a single part from a profile alone is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extras<'a> {
    /// Seam paint, indexed by the object label a path carries.
    pub seam_paint: &'a [SeamPaint],
    /// Commands the plate runs at a height, earliest first.
    pub markers: &'a [Marker],
    /// Strokes printed inside a layer, earliest layer first.
    pub in_layer: &'a [InLayerPolyline],
}

/// Writes G-code for a plate that carries its own paint, timeline and in-layer strokes.
pub fn generate_with_extras(
    layers: &[PlannedLayer],
    cfg: &PrinterConfig,
    object_name: Option<&str>,
    extras: &Extras<'_>,
) -> Result<Gcode, GcodeError> {
    generate_with_raft_height(layers, cfg, object_name, extras, cfg.first_layer_height)
}

/// Writes a job whose model first-layer height may differ from the raft thickness.
///
/// The header describes the model settings. The raft keeps its own per-layer
/// thickness for extrusion and placement, including during rate replay.
pub fn generate_with_raft_height(
    layers: &[PlannedLayer],
    cfg: &PrinterConfig,
    object_name: Option<&str>,
    extras: &Extras<'_>,
    raft_layer_height: f64,
) -> Result<Gcode, GcodeError> {
    let mut raft;
    let motion = if cfg.raft_layers > 0 && raft_layer_height != cfg.first_layer_height {
        cfg.validate()?;
        raft = cfg.clone();
        raft.first_layer_height = raft_layer_height;
        &raft
    } else {
        cfg
    };
    let write = |rates| write_moves(layers, motion, object_name, extras, rates);
    let mut w = write(motion::Rates::default())?;
    if w.rates
        .prepare_replay(cfg.max_volumetric_rate_slope_negative)
    {
        let rates = std::mem::take(&mut w.rates);
        drop(w);
        w = write(rates)?;
    }
    finish(w, cfg)
}

fn write_moves<'a>(
    layers: &[PlannedLayer],
    cfg: &'a PrinterConfig,
    object_name: Option<&str>,
    extras: &Extras<'_>,
    rates: motion::Rates,
) -> Result<Writer<'a>, GcodeError> {
    let seam_paint = extras.seam_paint;
    let markers = extras.markers;
    let in_layer = extras.in_layer;
    cfg.validate()?;
    if layers.is_empty() {
        return Err(GcodeError::NoLayers);
    }
    let extent = ModelExtent::of(layers);
    check_fit(extent, cfg)?;
    let (tx, ty) = placement(extent, cfg);
    let z0 = extent.min_z;
    let layer_count = layers.len();
    let mut w = Writer {
        cfg,
        out: String::new(),
        ordering_exit: None,
        footprints: Footprints::default(),
        pos: if cfg.origin_center {
            V2::ZERO
        } else {
            V2::new(0.5 * cfg.bed_x, 0.5 * cfg.bed_y)
        },
        z: 0.0,
        e_abs: 0.0,
        retracted: false,
        last_width: -1.0,
        last_height: f64::NAN,
        last_f: -1.0,
        last_feature: None,
        previous_feature: None,
        layer_fan_pwm: 0,
        fan_pwm: None,
        accel: 0.0,
        path_accel: 0.0,
        time: Planner::new(Tune::from_profile(cfg)),
        wipe_start: None,
        no_hop: false,
        drawn: Vec::new(),
        drawn_printed: Vec::new(),
        curled: Vec::new(),
        rates,
        loops: Vec::new(),
        layer_bead: 0.0,
        stats: GcodeStats::default(),
        bbox_set: false,
        labelled: false,
        object_names: object_names(layers, cfg, object_name),
        written_object: None,
        spiral: None,
        segs: Vec::new(),
        over_raft: false,
        layer_bridges: Vec::new(),
        moves: MovePlan::default(),
        layer: 0,
        head_z: 0.0,
        temperature: if cfg.first_nozzle_temp > 0.0 {
            cfg.first_nozzle_temp
        } else {
            cfg.nozzle_temp
        },
    };
    // The reference dialects hand a machine's start G-code where the part sits, so
    // its bed-mesh probe can be kept inside the plate the part leaves it.
    let print_min = (extent.xy.min.x + tx, extent.xy.min.y + ty);
    let print_max = (extent.xy.max.x + tx, extent.xy.max.y + ty);
    let bed_max = (
        cfg.bed_shape.iter().map(|p| p.0).fold(cfg.bed_x, f64::max),
        cfg.bed_shape.iter().map(|p| p.1).fold(cfg.bed_y, f64::max),
    );
    // The layer shape a machine's start G-code tests: vendor blocks pick a pressure
    // advance, a fan speed or a prime length from the layer height, and without these
    // the block reached the printer with its {if} markers intact. The nominal height is
    // a full layer's - the first layer may be taller, which is its own value.
    let first_layer_height = layers
        .first()
        .map(|layer| layer.print_z - layer.bottom_z)
        .unwrap_or(0.0);
    let layer_height = layers
        .iter()
        .skip(1)
        .map(|layer| layer.print_z - layer.bottom_z)
        .find(|height| *height > 1e-9)
        .unwrap_or(first_layer_height);
    // `input_filename_base` is the name the reference dialects put in a display
    // message: the output file without its extension.
    let input_filename_base = object_name
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(|name| name.rsplit('/').next().unwrap_or(name).to_owned())
        .map(|name| {
            name.rsplit_once('.')
                .map_or(name.clone(), |(stem, _)| stem.to_owned())
        })
        .unwrap_or_else(|| "output".to_owned());
    let extra = [
        ("{total_layers}", layer_count.to_string()),
        ("{total_layer_count}", layer_count.to_string()),
        ("{layer_height}", format!("{layer_height:.4}")),
        (
            "{initial_layer_print_height}",
            format!("{first_layer_height:.4}"),
        ),
        ("{first_layer_height}", format!("{first_layer_height:.4}")),
        ("{input_filename_base}", input_filename_base),
        (
            "{first_layer_print_min}",
            format!("{:.3},{:.3}", print_min.0, print_min.1),
        ),
        (
            "{first_layer_print_max}",
            format!("{:.3},{:.3}", print_max.0, print_max.1),
        ),
        (
            "{print_bed_max}",
            format!("{:.3},{:.3}", bed_max.0, bed_max.1),
        ),
        ("{max_print_height}", format!("{:.3}", cfg.max_z)),
        ("{extruded_weight_total}", "0.000".to_owned()),
    ];
    w.out.push_str(&cfg.fill(&cfg.start_gcode, &extra));
    w.out.push('\n');
    let _ = &extra;
    w.out.push_str("G90\n");
    w.out
        .push_str(if cfg.relative_e { "M83\n" } else { "M82\n" });
    w.out.push_str("G92 E0\n");
    if !cfg.cooling || !cfg.fan_always_on {
        w.out.push_str("M107\n");
        w.fan_pwm = Some(0);
    }
    let bed_first = if cfg.first_layer_bed_temp > 0.0 {
        cfg.first_layer_bed_temp
    } else {
        cfg.bed_temp
    };
    let start = cfg.fill(&cfg.start_gcode, &extra);
    let start_waits = start.contains("M190") || start.contains("M191");
    if !cfg.start_filament_gcode.trim().is_empty() {
        w.out.push_str(&cfg.fill(&cfg.start_filament_gcode, &extra));
        w.out.push('\n');
    }
    if cfg.autoemit_temperatures && cfg.first_layer_bed_temp > 0.0 {
        let _ = writeln!(w.out, "M140 S{bed_first}");
        if !start_waits {
            let _ = writeln!(w.out, "M190 S{bed_first}");
        }
    }
    if cfg.chamber_temp > 0.0 {
        let _ = writeln!(w.out, "M141 S{}", cfg.chamber_temp);
    }
    if cfg.chamber_minimal_temperature > 0.0 {
        let _ = writeln!(w.out, "M191 S{}", cfg.chamber_minimal_temperature);
    }
    if cfg.stuck_filament_detection {
        let _ = writeln!(w.out, "M591 D0 S1");
    }
    if cfg.machine_limits_usage == "emit_to_gcode" {
        w.out.push_str(&machine_limits(cfg));
    }
    if cfg.volumetric_e {
        let _ = writeln!(w.out, "M200 D{}", cfg.filament_diameter);
    }
    if cfg.firmware_retraction && cfg.flavor == Flavor::Marlin {
        let _ = writeln!(
            w.out,
            "M207 S{} F{}",
            cfg.retract_len,
            cfg.retract_speed * 60.0
        );
    }
    if cfg.autoemit_temperatures {
        let _ = writeln!(w.out, "M109 S{}", cfg.first_nozzle_temp);
    }
    if cfg.pressure_advance > 0.0 {
        match cfg.flavor {
            Flavor::Klipper => {
                let _ = writeln!(
                    w.out,
                    "SET_PRESSURE_ADVANCE ADVANCE={}",
                    cfg.pressure_advance
                );
            }
            Flavor::Marlin => {
                let _ = writeln!(w.out, "M900 K{}", cfg.pressure_advance);
            }
        }
    }
    if cfg.flavor == Flavor::Klipper && cfg.emit_print_stats {
        let _ = writeln!(w.out, "SET_PRINT_STATS_INFO TOTAL_LAYER={layer_count}");
    }
    if cfg.exclude_object {
        for (index, name) in w.object_names.iter().enumerate() {
            let object = index as u16;
            if let Some(centre) = object_centre(layers, object, tx, ty) {
                let _ = writeln!(
                    w.out,
                    "EXCLUDE_OBJECT_DEFINE NAME={} CENTER={:.3},{:.3}",
                    name, centre.0, centre.1
                );
            }
        }
    }
    let first = layers
        .iter()
        .find(|l| !l.paths.is_empty() || !l.reference.is_empty());
    let skirt = match first {
        Some(layer) => skirt_paths(layer, tx, ty, cfg),
        None => Vec::new(),
    };
    let footprint: Vec<V2> = layers
        .iter()
        .find(|l| !l.paths.is_empty())
        .map(|l| {
            l.paths
                .iter()
                .flat_map(|line| line.pts.iter().map(|p| V2::new(p.x + tx, p.y + ty)))
                .collect()
        })
        .unwrap_or_default();
    let hull_pts = hull(footprint);
    let raft_z = if cfg.raft_layers > 0 {
        cfg.raft_layers as f64 * cfg.first_layer_height + cfg.raft_contact_distance
    } else {
        0.0
    };
    let raft_poly = grow(&hull_pts, cfg.raft_first_layer_expansion);
    if cfg.raft_layers > 0 && raft_poly.len() >= 3 {
        for i in 0..cfg.raft_layers {
            let z = (i as f64 + 1.0) * cfg.first_layer_height + cfg.z_offset;
            let density = if i == 0 {
                cfg.raft_first_layer_density
            } else {
                0.5
            };
            let poly = if i == 0 {
                raft_poly.clone()
            } else {
                let extra = cfg.raft_expansion * i as f64;
                if extra > 0.0 {
                    grow(&hull_pts, extra)
                } else {
                    hull_pts.clone()
                }
            };
            let mut paths = raster_fill(
                &poly,
                cfg.line_width / density.max(0.05),
                cfg.line_width,
                Feature::Brim,
                0,
            );
            let _ = writeln!(
                w.out,
                ";LAYER_CHANGE\n;Z:{:.3}\n;HEIGHT:{:.3}\n;RAFT:{}",
                z, cfg.first_layer_height, i
            );
            w.last_height = cfg.first_layer_height;
            w.z_move(z);
            w.z = z;
            w.no_hop = true;
            w.last_feature = None;
            w.previous_feature = None;
            let count = paths.len();
            for i in 0..paths.len() {
                let next = paths.get(i + 1).map(|q| q.pts[0]);
                w.extrude(
                    &mut paths[i],
                    cfg.first_layer_height,
                    cfg.first_layer_speed,
                    true,
                    next,
                    None,
                )?;
            }
            if count > 0 {
                w.restore_limits();
            }
        }
    }
    let painted = |object: u16| {
        seam_paint
            .get(object as usize)
            .filter(|paint| !paint.is_empty())
    };
    let anchors = object_seam_anchors(layers, tx, ty);
    let mut printed = 0usize;
    let mut planned_rate = 0.0;
    let mut previous = overhang::Previous::default();
    let z_shift = cfg.z_offset;
    for layer in layers {
        // The preview's layer table: where this layer starts in the move list, and
        // what it is estimated to cost. A layer that is skipped below never gets an
        // entry, so the table has one row per layer the file prints.
        let first_move = if printed == 0 {
            0
        } else {
            w.moves.moves.len() as u32
        };
        let layer_seconds_from = w.time.seconds();
        w.layer = printed as u32;
        w.temperature = if printed == 0 && cfg.first_nozzle_temp > 0.0 {
            cfg.first_nozzle_temp
        } else {
            cfg.nozzle_temp
        };
        let height = layer.height();
        let z = layer.print_z - z0 + raft_z + z_shift;
        let z_bottom = layer.bottom_z - z0 + raft_z + z_shift;
        let first_layer = layer.first || printed == 0;
        w.over_raft = cfg.raft_layers > 0 && printed == cfg.raft_layers;
        let mut paths: Vec<Path> = layer
            .paths
            .iter()
            .filter_map(|l| {
                let paint = painted(l.object);
                path_from(l, tx, ty, layer.print_z, paint, cfg)
            })
            .collect();
        mark_holes(&mut paths);
        if cfg.seam == Seam::Aligned {
            align_to_anchor(&mut paths, &anchors, |object, pts| {
                painted(object).map(|paint| {
                    pts.iter()
                        .map(|q| paint.state([q.x - tx, q.y - ty, layer.print_z], cfg.line_width))
                        .collect()
                })
            });
        }
        if paths.is_empty() && !first_layer {
            continue;
        }
        if cfg.autoemit_temperatures
            && printed == 1
            && cfg.first_layer_bed_temp > 0.0
            && cfg.bed_temp != cfg.first_layer_bed_temp
        {
            let _ = writeln!(w.out, "M140 S{}", cfg.bed_temp);
        }
        let mut ordered: Vec<Path> = Vec::new();
        let mut sim = w.ordering_exit.unwrap_or(w.pos);
        let mut travel_total = 0.0;
        let with_skirt = printed < cfg.skirt_height && !skirt.is_empty();
        if with_skirt {
            let (o, end, travelled) = order(skirt.clone(), sim, Seam::Nearest, &[]);
            ordered.extend(o);
            sim = end;
            travel_total += travelled;
        }
        let shielded = match cfg.draft_shield.as_str() {
            "enabled" => true,
            "limited" => z <= cfg.draft_shield_height + 1e-9,
            _ => false,
        };
        if shielded {
            let off = cfg.skirt_distance;
            ordered.push(Path {
                pts: vec![
                    V2::new(extent.xy.min.x + tx - off, extent.xy.min.y + ty - off),
                    V2::new(extent.xy.max.x + tx + off, extent.xy.min.y + ty - off),
                    V2::new(extent.xy.max.x + tx + off, extent.xy.max.y + ty + off),
                    V2::new(extent.xy.min.x + tx - off, extent.xy.max.y + ty + off),
                ],
                width: vec![cfg.line_width; 4],
                closed: true,
                feature: Feature::Skirt,
                rank: -2,
                span: 0.0,
                flow: 1.0,
                overhang: 0.0,
                hole: false,
                object: PLATE_OBJECT,
            });
        }
        // The layer's own perimeter segments, which is what a travel can cut. Built before
        // the ordering because ordering is where a crossing can still be avoided: the
        // router only ever sees the walls already printed, and a move into an enclosed
        // interior crosses whichever way it is routed.
        let mut layer_walls: Vec<(V2, V2)> = Vec::new();
        for p in &paths {
            if !is_perimeter(p.feature) || p.pts.len() < 2 {
                continue;
            }
            let n = p.pts.len();
            let segments = if p.closed { n } else { n - 1 };
            for i in 0..segments {
                layer_walls.push((p.pts[i], p.pts[(i + 1) % n]));
            }
        }
        paths.sort_by_key(|p| p.rank);
        let mut ordered: Vec<Path> = ordered;
        // Adhesion and support first, one rank at a time, exactly as before: the skirt and
        // the brim have to go down before any part does, and support before the part it
        // holds. Ranks below zero are not islands; they belong to the plate.
        let (early, part): (Vec<Path>, Vec<Path>) = paths.into_iter().partition(|p| p.rank < 0);
        for group in rank_groups(early) {
            emit(
                group,
                &mut ordered,
                &mut sim,
                &mut travel_total,
                cfg,
                &layer_walls,
            );
        }
        // The order can avoid a crossing the router cannot, and the trade is measured: on
        // the torus, 127 crossings unrouted become 113 from the order alone for 26
        // millimetres more travel in 6 648 (0.4 %). It stays behind the flag the router
        // uses, because a setting that says "do not avoid crossings" has to mean it; with
        // both, the cut is 18.1 % against the router's 14.2 % on its own.
        if cfg.avoid_crossing_perimeters && part.len() > 1 {
            emit_islands(
                part,
                &mut ordered,
                &mut sim,
                &mut travel_total,
                cfg.seam,
                &layer_walls,
                cfg.line_width,
            );
        } else {
            for group in rank_groups(part) {
                emit(
                    group,
                    &mut ordered,
                    &mut sim,
                    &mut travel_total,
                    cfg,
                    &layer_walls,
                );
            }
        }
        let contiguous = !first_layer
            && w.moves
                .layers
                .last()
                .is_some_and(|prev| (prev.print_z - z_bottom).abs() < 1e-6);
        w.footprints.begin_layer(contiguous);
        if !contiguous {
            w.layer_bridges.clear();
        }
        let raft_speed = if w.over_raft {
            cfg.first_layer_speed_over_raft
        } else {
            0.0
        };
        let limit = crate::volumetric_limit(cfg);
        let below = previous.advance(layer, cfg, V2::new(tx, ty));
        let mut curled = Vec::new();
        let mut cooling_paths = Vec::with_capacity(ordered.len());
        let mut cooling_lengths = Vec::with_capacity(ordered.len());
        let mut cooling_speeds = Vec::with_capacity(ordered.len());
        let mut owners = Vec::with_capacity(ordered.len());
        let mut lengths = Vec::with_capacity(ordered.len());
        let mut local = Vec::with_capacity(ordered.len());
        let mut extrude_time = 0.;
        for (i, p) in ordered.iter().enumerate() {
            let requested = |air| {
                let section = widest_section(p, cfg, height);
                let mut speed = if p.feature.is_bridge() {
                    if !section.is_finite() || section <= 0.0 {
                        return Err(invalid_bridge(
                            p,
                            "flow must be finite and positive; check bridge_span_flow",
                        ));
                    }
                    bridge_speed_span(p, cfg)
                } else {
                    path_speed(p.feature, cfg, first_layer, air)
                };
                speed = speed.min(cfg.max_speed);
                if limit > 0.0 {
                    speed = speed.min(limit / section);
                }
                let owned = filament_speed_limit(p.feature, cfg);
                if owned > 0.0 {
                    speed = speed.min(owned);
                }
                if cfg.over_bridge_speed > 0.0 && w.path_over_bridge(p) {
                    speed = speed.min(cfg.over_bridge_speed);
                }
                if raft_speed > 0.0 {
                    speed = speed.min(raft_speed);
                }
                Ok(speed)
            };
            let mut add = |rung, length, speed| {
                owners.push((i, rung));
                cooling_paths.push(p);
                cooling_lengths.push(length);
                cooling_speeds.push(speed);
                extrude_time += length / speed;
            };
            if let Some(distances) = overhang::lengths(p, below.as_ref(), &mut curled) {
                lengths.push(distances.iter().sum());
                local.push(Some([f64::INFINITY; 5]));
                for (rung, len) in distances.into_iter().enumerate() {
                    if len > 0. {
                        add(rung, len, requested(rung as f64 / 4.)?);
                    }
                }
            } else {
                curled_obstacles(p, &mut curled);
                local.push(None);
                let len = perimeter(&p.pts, p.closed);
                lengths.push(len);
                add(0, len, requested(p.overhang)?);
            }
        }
        w.curled = curled;
        w.layer_bridges.clear();
        let layer_time = extrude_time + travel_total / cfg.travel_speed;
        let target = if first_layer {
            0.0
        } else {
            let mut target = cfg.min_layer_time;
            if cfg.slow_down_layer_time > 0.0 && layer_time < cfg.slow_down_layer_time {
                target = target.max(cfg.slow_down_layer_time);
            }
            if layer_time >= target {
                0.0
            } else {
                target
            }
        };
        let cooled = apply_cooling(
            &cooling_paths,
            &mut cooling_speeds,
            &cooling_lengths,
            cfg,
            target,
        );
        let mut speeds = vec![0.0_f64; ordered.len()];
        for ((i, rung), speed) in owners.into_iter().zip(cooling_speeds) {
            speeds[i] = speeds[i].max(speed);
            if let Some(profile) = &mut local[i] {
                profile[rung] = speed;
            }
        }
        planned_rate = limit_rate_slope(&ordered, &lengths, &mut speeds, cfg, height, planned_rate);
        if !cfg.before_layer_gcode.trim().is_empty() {
            let weight = format!("{:.3}", w.stats.volume_mm3 / 1000.0 * cfg.filament_density);
            let per_layer = [
                ("{layer_num}", printed.to_string()),
                ("{layer_z}", format!("{z:.3}")),
                ("{total_layers}", layer_count.to_string()),
                ("{extruded_weight_total}", weight),
            ];
            w.out
                .push_str(&cfg.fill(&cfg.before_layer_gcode, &per_layer));
            w.out.push('\n');
        }
        let _ = writeln!(
            w.out,
            ";LAYER_CHANGE\n;Z:{:.3}\n;HEIGHT:{:.3}\n;LAYER:{}",
            z, height, printed
        );
        w.last_height = height;
        if layer.first && !first_layer && cfg.print_sequence == PrintSequence::ByObject {
            let text = cfg.between_objects_gcode.trim();
            if !text.is_empty() {
                let per = [
                    ("{layer_num}", printed.to_string()),
                    ("{total_layers}", layer_count.to_string()),
                ];
                w.out.push_str(&cfg.fill(text, &per));
                w.out.push('\n');
            }
        }
        for marker in fired_markers(cfg, markers, z_bottom, z) {
            let label = match marker.kind {
                MarkerKind::Custom => "custom g-code",
                MarkerKind::Pause => "pause",
                MarkerKind::ColourChange => "colour change",
            };
            let text = marker.text.trim();
            if text.is_empty() {
                let _ = writeln!(
                    w.out,
                    "; {label} requested at Z{:.3} with no g-code set",
                    marker.z
                );
                continue;
            }
            let per = [
                ("{layer_z}", format!("{z:.3}")),
                ("{layer_num}", printed.to_string()),
                ("{total_layers}", layer_count.to_string()),
            ];
            w.out.push_str(&cfg.fill(text, &per));
            w.out.push('\n');
        }
        // The estimate is the time so far scaled up by the share of layers done, so a
        // first layer of a tall print is under one percent and has no share to scale
        // by: dividing by it wrote `M73 P0 Rinf` into the file.
        if cfg.remaining_times && printed > 0 {
            let done = (printed * 100) / layer_count.max(1);
            if done > 0 {
                let total = w.stats.est_seconds * 100.0 / done as f64;
                let left = (total - w.stats.est_seconds).max(0.0);
                let _ = writeln!(w.out, "M73 P{done} R{:.0}", (left / 60.0).ceil().max(0.0));
            }
        }
        if cfg.flavor == Flavor::Klipper && cfg.emit_print_stats {
            let _ = writeln!(w.out, "SET_PRINT_STATS_INFO CURRENT_LAYER={}", printed + 1);
        }
        if !cfg.relative_e {
            w.out.push_str("G92 E0\n");
            w.e_abs = 0.0;
        }
        if cfg.autoemit_temperatures
            && printed == 1
            && (cfg.first_nozzle_temp - cfg.nozzle_temp).abs() > 0.5
        {
            let _ = writeln!(w.out, "M104 S{}", cfg.nozzle_temp);
        }
        w.layer_fan_pwm = fan_pwm_for(printed, cfg, cooled);
        w.set_fan(w.layer_fan_pwm);
        if cfg.retract_layer_change {
            w.retract();
        }
        if layer.vase {
            if (w.z - z_bottom).abs() > 1e-6 {
                w.z_move(z_bottom);
                w.z = z_bottom;
            }
            w.spiral = Some(Spiral {
                z: z_bottom,
                from: z_bottom,
                rise: z - z_bottom,
                length: 0.0,
                done: 0.0,
            });
        } else {
            w.spiral = None;
            w.z_move(z);
            w.z = z;
        }
        w.stats.top_z = z.max(w.stats.top_z);
        w.last_feature = None;
        w.previous_feature = None;
        w.no_hop = true;
        w.drawn.clear();
        w.drawn_printed.clear();
        w.loops.clear();
        w.layer_bead = 0.0;
        for i in 0..ordered.len() {
            let next = ordered.get(i + 1).map(|q| q.pts[0]);
            w.extrude(
                &mut ordered[i],
                height,
                speeds[i],
                first_layer,
                next,
                below.as_ref().zip(local[i].as_ref()),
            )?;
        }
        w.restore_limits();
        w.print_in_layer(in_layer, z)?;
        w.moves.layers.push(PlannedLayerMoves {
            index: printed,
            print_z: z,
            bottom_z: z_bottom,
            first_move,
            move_count: w.moves.moves.len() as u32 - first_move,
            seconds: w.time.seconds() - layer_seconds_from,
        });
        if !cfg.layer_gcode.trim().is_empty() {
            let weight = format!("{:.3}", w.stats.volume_mm3 / 1000.0 * cfg.filament_density);
            let per_layer = [
                ("{layer_num}", printed.to_string()),
                ("{layer_z}", format!("{z:.3}")),
                ("{total_layers}", layer_count.to_string()),
                ("{extruded_weight_total}", weight),
            ];
            w.out.push_str(&cfg.fill(&cfg.layer_gcode, &per_layer));
            w.out.push('\n');
        }
        printed += 1;
    }
    w.stats.layers = printed;
    w.retract();
    let top = (w.z + 10.0).min(cfg.max_z);
    w.z_move(top);
    // The finish retract and lift are the last layer's moves: the plan covers the whole
    // file, so the table's last row has to as well.
    if let Some(last) = w.moves.layers.last_mut() {
        last.move_count = w.moves.moves.len() as u32 - last.first_move;
    }
    // The end of the print is the last layer as far as a machine's end G-code is
    // concerned: `{if layer_z < max_print_height}` lifts the head for a tall part
    // and leaves it where it is for a short one.
    w.close_object();
    let mut ending = extra.to_vec();
    ending.push(("{layer_z}", format!("{:.3}", extent.max_z)));
    ending.push(("{layer_num}", layer_count.to_string()));
    if !cfg.end_filament_gcode.trim().is_empty() {
        w.out.push_str(&cfg.fill(&cfg.end_filament_gcode, &ending));
        w.out.push('\n');
    }
    w.out.push_str(&cfg.fill(&cfg.end_gcode, &ending));
    w.out.push('\n');
    if cfg.idle_temp > 0.0 {
        let _ = writeln!(w.out, "M104 S{:.0}", cfg.idle_temp);
    }
    let area = cfg.filament_area();
    w.stats.filament_mm = w.stats.volume_mm3 / area;
    w.stats.filament_g = w.stats.volume_mm3 / 1000.0 * cfg.filament_density;
    w.stats.est_seconds = w.time.finish();
    Ok(w)
}

fn finish(w: Writer<'_>, cfg: &PrinterConfig) -> Result<Gcode, GcodeError> {
    let stats = w.stats.clone();
    let mut head = String::new();
    let _ = writeln!(
        head,
        "; generated by hfw (clean-room Rust engine) - ALPHA, verify before printing"
    );
    let _ = writeln!(head, "; printer = {}", cfg.name);
    let _ = writeln!(head, "; layers = {}", stats.layers);
    let _ = writeln!(
        head,
        "; layer_height = {} first_layer_height = {}",
        cfg.layer_height, cfg.first_layer_height
    );
    let _ = writeln!(
        head,
        "; line_width = {} walls = {} infill = {} {}",
        cfg.line_width, cfg.walls, cfg.infill_density, cfg.infill_pattern
    );
    let _ = writeln!(
        head,
        "; nozzle_temp = {} bed_temp = {}",
        cfg.nozzle_temp, cfg.bed_temp
    );
    let _ = writeln!(
        head,
        "; estimated printing time = {:.0} s ({})",
        stats.est_seconds,
        if w.time.is_modelled() {
            "acceleration and cornering planned"
        } else {
            "kinematic only: the profile describes no acceleration"
        }
    );
    let _ = writeln!(
        head,
        "; filament used = {:.1} mm ({:.2} g, {:.0} mm3)",
        stats.filament_mm, stats.filament_g, stats.volume_mm3
    );
    for (label, value) in metadata_lines(cfg) {
        let _ = writeln!(head, "; {label} = {value}");
    }
    for finding in cfg.audit() {
        let _ = writeln!(head, "; AUDIT: {}", finding.line());
    }
    let mut thumbnails: Vec<crate::thumb::Image> = Vec::new();
    if !cfg.thumbnails.is_empty() {
        let specs: Vec<crate::thumb::Spec> = cfg
            .thumbnails
            .iter()
            .map(|t| crate::thumb::Spec {
                width: t.width,
                height: t.height,
                format: match t.format.unwrap_or(cfg.thumbnails_format) {
                    hfw_config::ThumbnailFormat::Png => crate::thumb::Format::Png,
                    hfw_config::ThumbnailFormat::Qoi => crate::thumb::Format::Qoi,
                },
            })
            .collect();
        let margin = 1.0;
        let extent = (
            (stats.bbox_min.x - margin).min(stats.bbox_max.x),
            (stats.bbox_min.y - margin).min(stats.bbox_max.y),
            stats.bbox_max.x.max(stats.bbox_min.x) + margin,
            stats.bbox_max.y.max(stats.bbox_min.y) + margin,
        );
        thumbnails = crate::thumb::payloads(&w.segs, &specs, extent);
        if !cfg.binary_gcode {
            head.push_str(&crate::thumb::comment_block(&thumbnails));
        }
    }
    let substituted = substitute(&format!("{head}{}", w.out), cfg)?;
    Ok(Gcode {
        text: substituted,
        stats,
        thumbnails,
        moves: w.moves,
    })
}

/// The identity settings that reach the file as header comments.
///
/// These change no motion, and that is the point: the file records what it was
/// sliced for, which is how a plate two weeks later traces back to a filament
/// and a machine. A profile that leaves one empty writes no line for it.
fn metadata_lines(cfg: &PrinterConfig) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let pairs = [
        ("printer_model", &cfg.printer_model),
        ("printer_variant", &cfg.printer_variant),
        ("printer_vendor", &cfg.printer_vendor),
        ("printer_notes", &cfg.printer_notes),
        ("notes", &cfg.notes),
        ("filament_type", &cfg.filament_type),
        ("filament_vendor", &cfg.filament_vendor),
        ("filament_colour", &cfg.filament_colour),
        ("filament_notes", &cfg.filament_notes),
        ("custom_parameters_print", &cfg.custom_parameters_print),
        (
            "custom_parameters_filament",
            &cfg.custom_parameters_filament,
        ),
        ("custom_parameters_printer", &cfg.custom_parameters_printer),
        ("template_custom_gcode", &cfg.template_custom_gcode),
        ("default_print", &cfg.default_print),
        ("default_material", &cfg.default_material),
        ("default_tool_print", &cfg.default_tool_print),
    ];
    for (label, value) in pairs {
        let value = value.trim();
        if !value.is_empty() {
            out.push((label, value.replace('\n', " ")));
        }
    }
    if cfg.filament_soluble {
        out.push(("filament_soluble", "1".to_owned()));
    }
    if cfg.filament_abrasive {
        out.push(("filament_abrasive", "1".to_owned()));
    }
    if cfg.silent_mode {
        out.push(("silent_mode", "1".to_owned()));
    }
    out
}

/// Applies `gcode_substitutions` to the finished text.
///
/// The dialect writes four entries per pass: what to find, what to put there,
/// flag letters and a note. `r` marks a regular expression (this always uses
/// one, which is why a literal pattern needs no escape beyond what regex
/// syntax already means), `i` ignores case, `w` requires whole words, `s` lets
/// `.` cross newlines. A pass that fails to compile is an error rather than a
/// silent no-op: a substitution a profile relies on going missing is a print
/// that runs the wrong commands.
fn substitute(text: &str, cfg: &PrinterConfig) -> Result<String, GcodeError> {
    if cfg.gcode_substitutions.is_empty() {
        return Ok(text.to_owned());
    }
    let mut out = text.to_owned();
    for pass in &cfg.gcode_substitutions {
        let mut pattern = if pass.flags.contains('r') {
            pass.pattern.clone()
        } else {
            regex::escape(&pass.pattern)
        };
        if pass.flags.contains('w') {
            pattern = format!("\\b{pattern}\\b");
        }
        let mut builder = regex::RegexBuilder::new(&pattern);
        builder.case_insensitive(pass.flags.contains('i'));
        builder.dot_matches_new_line(pass.flags.contains('s'));
        let regex = builder
            .build()
            .map_err(|error| GcodeError::BadSubstitution {
                pattern: pass.pattern.clone(),
                reason: error.to_string(),
            })?;
        let replaced = regex.replace_all(&out, pass.format.as_str()).into_owned();
        let note = pass.note.trim();
        let marker = if note.is_empty() {
            format!("; substituted {} -> {}", pass.pattern, pass.format)
        } else {
            format!("; substituted {} -> {} ({note})", pass.pattern, pass.format)
        };
        out = format!("{marker}\n{replaced}");
    }
    Ok(out)
}

/// True when a requested height falls inside the layer being emitted.
fn marker_fires(height: f64, z_bottom: f64, z: f64) -> bool {
    height > z_bottom + 1e-9 && height <= z + 1e-9
}

/// The markers that fire on the layer spanning `z_bottom` to `z`, earliest first.
///
/// The profile's own pause and colour-change heights become markers here, so one
/// ordering rule covers both: a marker placed at a height and one the profile asks
/// for at the same height come out in the order the user's list gives, and two at
/// different heights always come out lowest first.
///
/// A typed marker takes its command from the printer profile, never from the
/// marker's own text: a pause is whatever `pause_print_gcode` says it is, so the same
/// plate pauses correctly on two printers. A user with their own line to write wants
/// a custom marker.
fn fired_markers<'a>(
    cfg: &'a PrinterConfig,
    markers: &'a [Marker],
    z_bottom: f64,
    z: f64,
) -> Vec<Marker> {
    let mut fired: Vec<Marker> = cfg
        .pause_heights
        .iter()
        .map(|height| Marker {
            z: *height,
            kind: MarkerKind::Pause,
            text: cfg.pause_print_gcode.clone(),
        })
        .chain(cfg.colour_change_heights.iter().map(|height| Marker {
            z: *height,
            kind: MarkerKind::ColourChange,
            text: cfg.color_change_gcode.clone(),
        }))
        .filter(|marker| marker_fires(marker.z, z_bottom, z))
        .collect();
    fired.extend(
        markers
            .iter()
            .filter(|marker| marker_fires(marker.z, z_bottom, z))
            .map(|marker| Marker {
                z: marker.z,
                kind: marker.kind,
                text: match marker.kind {
                    MarkerKind::Custom => marker.text.clone(),
                    MarkerKind::Pause => cfg.pause_print_gcode.clone(),
                    MarkerKind::ColourChange => cfg.color_change_gcode.clone(),
                },
            }),
    );
    fired.sort_by(|a, b| a.z.total_cmp(&b.z));
    fired
}

fn sanitise(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c.to_ascii_uppercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("HFW_MODEL");
    }
    out
}

#[cfg(test)]
mod tests {

    /// The internal bridge's own speed and acceleration, and what happens when a profile does
    /// not ask for them.
    ///
    /// Negative is the sentinel for "not asked for" and falls back to the external bridge's
    /// value; zero on the acceleration is not a sentinel but the profile saying it wants the
    /// machine's own acceleration kept, exactly as `bridge_acceleration` reads.
    #[test]
    fn an_internal_bridge_takes_its_own_speed_when_the_profile_names_one() {
        let mut cfg = PrinterConfig {
            bridge_speed: 40.0,
            bridge_acceleration: 3000.0,
            ..PrinterConfig::default()
        };
        assert_eq!(
            path_speed(Feature::InternalBridge, &cfg, false, 0.0),
            path_speed(Feature::Bridge, &cfg, false, 0.0),
            "unset, an internal bridge prints at the external bridge's speed"
        );
        assert_eq!(
            base_accel(Feature::InternalBridge, &cfg, false),
            base_accel(Feature::Bridge, &cfg, false),
            "and at its acceleration"
        );

        cfg.internal_bridge_speed = 60.0;
        cfg.internal_bridge_acceleration = 1500.0;
        assert_eq!(
            path_speed(Feature::InternalBridge, &cfg, false, 0.0),
            60.0,
            "the profile's own internal bridge speed wins when it is named"
        );
        assert_eq!(
            base_accel(Feature::InternalBridge, &cfg, false),
            1500.0,
            "so does its acceleration"
        );
        assert_eq!(
            path_speed(Feature::Bridge, &cfg, false, 0.0),
            40.0,
            "and the external bridge is untouched"
        );

        cfg.internal_bridge_acceleration = 0.0;
        assert_eq!(
            base_accel(Feature::InternalBridge, &cfg, false),
            0.0,
            "zero means the machine keeps its own acceleration, not 'use the bridge's'"
        );
    }

    /// A footprint for the island tests: a closed ring of eight vertices.
    fn ring(cx: f64, cy: f64, r: f64, feature: Feature, rank: i32) -> Path {
        let n = 8;
        let pts: Vec<V2> = (0..n)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / n as f64;
                V2::new(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        Path {
            width: vec![0.4; n],
            pts,
            closed: true,
            feature,
            rank,
            span: 0.0,
            flow: 1.0,
            overhang: 0.0,
            hole: false,
            object: 0,
        }
    }

    /// Islands are measured between drawn segments, not between boxes.
    ///
    /// A box cannot tell a ring from the hole it surrounds: the inner loop of a wall sits
    /// inside the outer loop and is its own footprint, two beads in. The ring two beads out
    /// is the same island, because a gap strand belongs with the wall it fills against.
    #[test]
    fn an_island_is_measured_between_the_beads_not_between_the_boxes() {
        let paths = vec![
            ring(0.0, 0.0, 10.0, Feature::Outer, 0),
            ring(0.0, 0.0, 8.0, Feature::Solid, 40),
        ];
        let labels = islands(&paths, 0.6);
        assert_ne!(
            labels[0], labels[1],
            "a solid two millimetres inside a wall is its own footprint"
        );

        let touching = vec![
            ring(0.0, 0.0, 10.0, Feature::Outer, 0),
            ring(0.0, 0.0, 9.8, Feature::Thin, 30),
        ];
        let labels = islands(&touching, 0.6);
        assert_eq!(
            labels[0], labels[1],
            "a strand a fifth of a millimetre from the wall belongs with it"
        );

        let apart = vec![
            ring(0.0, 0.0, 10.0, Feature::Outer, 0),
            ring(100.0, 0.0, 10.0, Feature::Outer, 0),
        ];
        let labels = islands(&apart, 0.6);
        assert_ne!(labels[0], labels[1], "two parts on a plate are two islands");
    }

    /// One island is printed to completion before the next one starts.
    ///
    /// The rank-major order this replaces prints every island once per rank, and every hop
    /// between islands is a travel out of walls that are already there. Measured on the
    /// Benchy: 34 288 mm of travel and 1 263 crossings rank-major, 27 948 mm and 1 196 with
    /// islands, and 2 544 retractions become 2 248.
    #[test]
    fn an_island_finishes_before_the_next_one_starts() {
        let paths = vec![
            ring(0.0, 0.0, 10.0, Feature::Outer, 0),
            ring(0.0, 0.0, 9.9, Feature::Solid, 40),
            ring(100.0, 0.0, 10.0, Feature::Outer, 0),
            ring(100.0, 0.0, 9.9, Feature::Solid, 40),
        ];
        let (out, _, _) = order_islands(paths, V2::new(-1.0, 0.0), Seam::Nearest, &[], 0.4);
        let order: Vec<Feature> = out.iter().map(|p| p.feature).collect();
        assert_eq!(
            order,
            vec![
                Feature::Outer,
                Feature::Solid,
                Feature::Outer,
                Feature::Solid
            ],
            "the first island is finished before the second one is touched"
        );
        assert!(
            out[2].pts[0].x > 50.0 && out[3].pts[0].x > 50.0,
            "and the second island is the one a hundred millimetres away"
        );
    }
    /// The seam of every loop of one object lands on the vertex nearest the anchor.
    ///
    /// Measured on the Benchy hull before this: the rear-face seam wandered between
    /// 174.4 and 178.5 mm and alternated with 172.9 mm, which is the diagonal streak a
    /// printed wall shows. With a fixed anchor per object, layers 42 to 53 put it between
    /// 174.4 and 175.5 mm.
    #[test]
    fn an_aligned_seam_starts_at_the_vertex_nearest_its_object_anchor() {
        let mut paths = vec![
            ring(0.0, 0.0, 10.0, Feature::Outer, 0),
            ring(50.0, 0.0, 4.0, Feature::Outer, 0),
        ];
        let mut anchors = HashMap::new();
        anchors.insert(0u16, V2::new(0.0, 10.0));
        align_to_anchor(&mut paths, &anchors, |_, _| None);
        for p in &paths {
            let first = p.pts[0];
            let nearest = p.pts.iter().cloned().fold(first, |a, b| {
                if b.dist(V2::new(0.0, 10.0)) < a.dist(V2::new(0.0, 10.0)) {
                    b
                } else {
                    a
                }
            });
            assert_eq!(
                first, nearest,
                "the loop starts at the anchor-nearest vertex"
            );
        }
        assert!(
            paths[0].pts[0].y > 9.0,
            "which for the ring is its rear vertex"
        );
    }

    #[test]
    fn a_collapsed_ring_is_not_printed() {
        // Three vertices on top of one another enclose nothing: a blob where the nozzle stood still,
        // and — drawn — a tab on the wall, one per layer, in a column.
        let collapsed = vec![
            V2::new(72.0, 102.0),
            V2::new(72.05, 102.0),
            V2::new(72.0, 102.02),
        ];
        assert!(is_degenerate_ring(&collapsed, 0.4));

        // A one-bead ring is not degenerate: a 0.4 mm bead's area is the yardstick.
        let bead_ring = vec![
            V2::new(0.0, 0.0),
            V2::new(0.4, 0.0),
            V2::new(0.4, 0.4),
            V2::new(0.0, 0.4),
        ];
        assert!(!is_degenerate_ring(&bead_ring, 0.4));
    }

    #[test]
    fn a_sliver_is_dropped_and_a_corner_is_not() {
        // A contour that leaves the path by 0.2 mm and comes straight back is plastic in the
        // wrong place: printed it is a bead out and a bead back, and shown it is a tab standing
        // out of the wall — on an aligned seam, one per layer, in a column.
        // The measured shape, from the Benchy's stern at 0.2 mm: down the wall 8.6 mm, then
        // 0.22 mm straight back up it.
        let mut pts = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 8.6),
            V2::new(10.06, 8.4),
            V2::new(10.0, 20.0),
        ];
        let mut width = vec![0.4; pts.len()];
        drop_slivers(&mut pts, &mut width, 0.6);
        assert_eq!(pts.len(), 3, "the excursion should be gone: {pts:?}");

        // The corner of a rectangular feature turns by ninety degrees and is untouched: a wall
        // with its corners filed off is a different part.
        let mut box_pts = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 10.0),
            V2::new(0.0, 10.0),
        ];
        let mut box_width = vec![0.4; 4];
        drop_slivers(&mut box_pts, &mut box_width, 0.6);
        assert_eq!(box_pts.len(), 4, "a corner must survive: {box_pts:?}");
    }
    use super::*;

    fn loop_of(pts: &[(f64, f64)]) -> Path {
        Path {
            pts: pts.iter().map(|&(x, y)| V2::new(x, y)).collect(),
            width: vec![0.4; pts.len()],
            closed: true,
            feature: Feature::Inner,
            rank: 10,
            span: 0.0,
            flow: 1.0,
            overhang: 0.0,
            hole: false,
            object: 0,
        }
    }

    fn line_of(pts: &[(f64, f64)]) -> Path {
        let mut path = loop_of(pts);
        path.closed = false;
        path
    }

    fn wall() -> Vec<(V2, V2)> {
        let a = V2::new(3.9, -1.0);
        let b = V2::new(4.1, -1.0);
        let c = V2::new(4.1, 1.0);
        let d = V2::new(3.9, 1.0);
        vec![(a, b), (b, c), (c, d), (d, a)]
    }

    fn origin() -> V2 {
        V2::new(0.0, 0.0)
    }

    #[test]
    fn path_from_rotates_a_painted_outer_wall_to_the_painted_face() {
        let cfg = PrinterConfig::default();
        let line = Line {
            pts: vec![
                V2::new(0.2, 19.8),
                V2::new(0.2, 0.2),
                V2::new(19.8, 0.2),
                V2::new(19.8, 19.8),
            ],
            width: vec![0.4; 4],
            closed: true,
            kind: Kind::Side(0),
            flow: 1.0,
            overhang: 0.0,
            object: 0,
        };
        let plain = path_from(&line, 0.0, 0.0, 0.1, None, &cfg).expect("a closed loop builds");
        assert!(
            plain.pts[0].x < 5.0,
            "the unpainted seam starts on the left-hand side, at {:?}",
            plain.pts[0]
        );
        let paint = SeamPaint {
            enforced: vec![[[20.0, 0.0, 0.0], [20.0, 20.0, 0.0], [20.0, 20.0, 20.0]]],
            blocked: Vec::new(),
        };
        let painted =
            path_from(&line, 0.0, 0.0, 0.1, Some(&paint), &cfg).expect("a closed loop builds");
        assert!(
            painted.pts[0].x > 15.0,
            "the painted seam starts on the painted face, at {:?}",
            painted.pts[0]
        );
    }

    #[test]
    fn a_painted_seam_goes_where_it_was_painted_and_leaves_a_blocked_face() {
        let pts = [
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 10.0),
            V2::new(0.0, 10.0),
        ];
        let base = seam_index(&pts);
        assert_eq!(base, 2, "the rear-right corner is the unpainted seam");

        let enforced = SeamPaint {
            enforced: vec![
                [[0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [0.0, 10.0, 10.0]],
                [[0.0, 0.0, 0.0], [0.0, 10.0, 10.0], [0.0, 0.0, 10.0]],
            ],
            blocked: Vec::new(),
        };
        let at = painted_seam(&pts, 0.1, &enforced, 0.4, Some(base)).expect("a vertex is picked");
        assert_eq!(
            at, 3,
            "the seam moved onto the painted face, at its rear-most vertex"
        );

        let blocked = SeamPaint {
            enforced: Vec::new(),
            blocked: vec![
                [[10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [10.0, 10.0, 10.0]],
                [[10.0, 0.0, 0.0], [10.0, 10.0, 10.0], [10.0, 0.0, 10.0]],
            ],
        };
        let at = painted_seam(&pts, 0.1, &blocked, 0.4, Some(base)).expect("a vertex is picked");
        assert_ne!(at, base, "a blocked seam moves off the painted face");
        assert_eq!(at, 3, "the nearest unblocked vertex takes it");

        let everything = SeamPaint {
            enforced: Vec::new(),
            blocked: vec![
                [[-1.0, -1.0, 0.0], [11.0, -1.0, 0.0], [11.0, 11.0, 10.0]],
                [[-1.0, -1.0, 0.0], [11.0, 11.0, 10.0], [-1.0, 11.0, 0.0]],
            ],
        };
        let at = painted_seam(&pts, 0.1, &everything, 0.4, Some(base));
        assert_eq!(
            at,
            Some(base),
            "a loop with nowhere left keeps the profile's seam rather than failing"
        );
    }

    fn arc_points(start: f64, end: f64, radius: f64, steps: usize) -> Vec<(f64, f64)> {
        (0..=steps)
            .map(|i| {
                let angle = start + (end - start) * i as f64 / steps as f64;
                (radius * angle.cos(), radius * angle.sin())
            })
            .collect()
    }

    fn arcs(pts: &[(f64, f64)]) -> Vec<f64> {
        fit_runs(
            &pts.iter().map(|&(x, y)| V2::new(x, y)).collect::<Vec<_>>(),
            false,
            0.025,
        )
        .into_iter()
        .filter_map(|run| match run {
            Run::Arc { length, .. } => Some(length),
            Run::Line { .. } => None,
        })
        .collect()
    }

    #[test]
    fn corners_on_a_circle_do_not_make_the_sides_arcs() {
        assert!(arcs(&[(0., 0.), (40., 0.), (40., 12.), (0., 12.)]).is_empty());
        let mut path = arc_points(0., 0.5, 10., 10);
        path.push((-10., 0.));
        assert_eq!(arcs(&path).len(), 1);
        assert!((arcs(&path)[0] - 5.).abs() < 0.001);
    }

    #[test]
    fn a_quarter_circle_becomes_one_arc_of_the_right_length() {
        let pts = arc_points(0.0, std::f64::consts::FRAC_PI_2, 2.0, 40);
        let found = arcs(&pts);
        let length: f64 = found.iter().sum();
        assert!(
            (length - std::f64::consts::FRAC_PI_2 * 2.0).abs() < 0.02,
            "a quarter circle of radius 2 is 3.14 mm, fitted {length:.3} mm in {} arc(s)",
            found.len()
        );
    }

    #[test]
    fn a_path_that_laps_its_own_circle_is_not_one_arc() {
        // The two ends of a lapping run sit close together, so a single G2 would
        // sweep the short way and deposit a fraction of the planned plastic.
        let mut pts = arc_points(0.0, 2.0 * std::f64::consts::TAU, 0.4, 60);
        pts.pop();
        pts.extend(
            arc_points(0.0, 1.2 * std::f64::consts::TAU, 0.4, 40)
                .into_iter()
                .skip(1),
        );
        let found = arcs(&pts);
        let planned: f64 = pts
            .windows(2)
            .map(|w| V2::new(w[0].0, w[0].1).dist(V2::new(w[1].0, w[1].1)))
            .sum();
        let fitted: f64 = found.iter().sum();
        assert!(
            fitted >= 0.8 * planned,
            "the plan is {planned:.2} mm of path, the arcs claim {fitted:.2} mm in {} arc(s)",
            found.len()
        );
    }

    #[test]
    fn vertices_that_nearly_coincide_do_not_become_an_arc_about_their_own_start() {
        let pts = [
            (0.0, 0.0),
            (0.0002, 0.0),
            (0.0004, 0.0),
            (5.0, 0.0),
            (10.0, 0.0),
        ];
        assert!(
            arcs(&pts).is_empty(),
            "a radius at the scale of the tolerance is not an arc the printer can draw"
        );
    }

    #[test]
    fn a_slope_limit_solves_the_cap_against_the_widest_section() {
        let cfg = PrinterConfig {
            max_volumetric_rate_slope_positive: 1.0,
            max_volumetric_rate_slope_negative: 1.0,
            flow: 1.0,
            ..PrinterConfig::default()
        };
        let height = 0.2;
        let speed = 25.0;

        let uniform = line_of(&[(0.0, 0.0), (10.0, 0.0)]);
        let mut widths = vec![0.4; uniform.pts.len()];
        widths[0] = 0.3;
        widths[1] = 0.6;
        let varying = Path {
            width: widths,
            ..line_of(&[(0.0, 0.0), (10.0, 0.0)])
        };

        let slow = [0.4 * height * speed];
        let mut speeds = vec![speed, speed];
        let last = limit_rate_slope(
            &[uniform.clone(), varying.clone()],
            &[10.0, 10.0],
            &mut speeds,
            &cfg,
            height,
            slow[0],
        );
        assert!(
            speeds[1] < speed,
            "the widening bead was left at {} mm/s",
            speeds[1]
        );
        let widest = 0.6 * height * speeds[1];
        let allowed = slow[0] + 1.0 * 10.0 / speeds[1];
        assert!(
            widest <= allowed + 1e-6,
            "the bead's widest section still steps the rate past the cap"
        );
        assert!(last > 0.0);

        let mut flat = vec![speed, speed];
        let mut widths_uniform = varying.clone();
        widths_uniform.width = vec![0.4; 2];
        limit_rate_slope(
            &[uniform, widths_uniform],
            &[10.0, 10.0],
            &mut flat,
            &cfg,
            height,
            slow[0],
        );
        assert!(
            flat[1] > speeds[1],
            "a uniform bead must not be slowed as far as a widening one"
        );
    }

    #[test]
    fn an_object_rank_keeps_objects_in_block_order() {
        assert_eq!(object_rank(0, -3), -3);
        assert_eq!(object_rank(1, -3), 997);
        assert!(
            object_rank(1, -3) > object_rank(0, 43),
            "a later object's support must print after the previous object's infill"
        );
        assert_eq!(object_rank(2, 43), 2043);
    }

    #[test]
    fn the_aligned_seam_holds_still_when_the_tessellation_moves() {
        let ring = |count: usize, phase: f64| -> Vec<V2> {
            (0..count)
                .map(|i| {
                    let angle = phase + std::f64::consts::TAU * i as f64 / count as f64;
                    V2::new(100.0 + 20.0 * angle.cos(), 50.0 + 20.0 * angle.sin())
                })
                .collect()
        };
        let coarse = ring(64, 0.0);
        let shifted = ring(97, 0.31);
        let a = coarse[seam_index(&coarse)];
        let b = shifted[seam_index(&shifted)];
        assert!(
            a.dist(b) < 1.0,
            "a re-tessellated cross-section moved the seam from {a:?} to {b:?}"
        );
        assert!(
            a.y > 69.5 && b.y > 69.5,
            "the seam belongs at the rear, on the bed's +Y side: {a:?} {b:?}"
        );
    }

    #[test]
    fn a_corner_away_from_the_rear_does_not_pull_the_seam_to_itself() {
        let mut profile = vec![
            V2::new(10.0, 10.0),
            V2::new(11.0, 0.0),
            V2::new(10.0, -10.0),
            V2::new(-10.0, -10.0),
            V2::new(-10.0, 10.0),
        ];
        let at = seam_index(&profile);
        assert!(
            profile[at].y > 5.0,
            "the sharp corner at +X is not the rear; the seam was put at {:?}",
            profile[at]
        );
        profile.rotate_left(2);
        let rotated = seam_index(&profile);
        assert!(
            profile[rotated].y > 5.0,
            "rotating the same loop must not move the seam: {:?}",
            profile[rotated]
        );
    }

    #[test]
    fn a_travel_that_only_touches_a_wall_is_not_a_crossing() {
        let seg = [(V2::new(5.0, -5.0), V2::new(5.0, 5.0))];
        assert!(crosses(origin(), V2::new(10.0, 0.0), &seg));
        assert!(
            !crosses(V2::new(5.0, 0.0), V2::new(10.0, 0.0), &seg),
            "a move that starts on the wall it was clipped by is not a crossing"
        );
        assert!(!crosses(V2::new(0.0, 20.0), V2::new(10.0, 20.0), &seg));
    }

    #[test]
    fn the_loop_entry_that_avoids_a_printed_wall_wins() {
        let round = loop_of(&[(5.0, 0.0), (5.0, 10.0), (-6.0, 10.0), (-6.0, 0.0)]);
        assert_eq!(
            choose_entry(&round, origin(), &wall(), 0.0, None),
            Some((3, false))
        );
        assert_eq!(
            choose_entry(&round, origin(), &[], 0.0, None),
            None,
            "with nothing printed there is nothing to avoid"
        );
    }

    #[test]
    fn the_detour_cap_keeps_the_nearest_entry() {
        let round = loop_of(&[(5.0, 0.0), (5.0, 10.0), (-6.0, 10.0), (-6.0, 0.0)]);
        assert_eq!(
            choose_entry(&round, origin(), &wall(), 0.5, None),
            None,
            "the only free entry is a whole millimetre further out"
        );
    }

    #[test]
    fn a_free_entry_that_sends_the_next_travel_through_a_wall_is_passed_over() {
        let round = loop_of(&[(5.0, 0.0), (5.0, 10.0), (-6.0, 10.0), (-6.0, 0.0)]);
        let drawn = wall();
        assert_eq!(
            choose_entry(&round, origin(), &drawn, 0.0, Some(V2::new(5.0, 0.0))),
            Some((1, false)),
            "entering at (-6,0) is free on the way in but its exit runs straight \
             through the wall, so the far corner wins instead"
        );
    }

    #[test]
    fn a_flat_rear_edge_takes_its_seam_from_the_centre_line() {
        let pts = [
            V2::new(-10.0, 0.0),
            V2::new(-2.0, 5.0),
            V2::new(3.0, 5.0),
            V2::new(10.0, 0.0),
            V2::new(0.0, -8.0),
        ];
        assert_eq!(
            seam_index(&pts),
            1,
            "both rear corners are level, so the one nearer the centre line takes the seam"
        );
        let tilted = [
            V2::new(-10.0, 0.0),
            V2::new(-2.0, 5.0),
            V2::new(3.0, 4.5),
            V2::new(10.0, 0.0),
            V2::new(0.0, -8.0),
        ];
        assert_eq!(
            seam_index(&tilted),
            1,
            "the rearmost corner wins outright, centre line or not"
        );
    }

    #[test]
    fn a_seam_keeps_its_enforced_paint_point() {
        let flat = [(-10.0, -4.0), (10.0, -4.0), (10.0, 4.0), (-10.0, 4.0)];
        let mut paths = vec![loop_of(&flat)];
        let mut anchors = HashMap::new();
        anchors.insert(0u16, V2::new(0.0, 20.0));
        let states = vec![Painted::Enforced; paths[0].pts.len()];
        align_to_anchor(&mut paths, &anchors, |_, _| Some(states.clone()));
        assert_eq!(
            paths[0].pts[0],
            V2::new(-10.0, -4.0),
            "an enforced seam point is not moved by the anchor"
        );
        assert_eq!(paths[0].width[0], 0.4, "the width follows its vertex");
    }

    #[test]
    fn an_open_line_is_flipped_when_its_near_end_crosses() {
        let line = line_of(&[(6.0, 0.0), (6.0, 5.0)]);
        assert_eq!(
            choose_entry(&line, origin(), &wall(), 0.0, None),
            Some((0, true)),
            "the near end sits behind the wall, so the line prints towards the nozzle"
        );
        assert_eq!(
            choose_entry(&line, origin(), &wall(), 0.5, None),
            None,
            "flipping adds 1.8 mm, which a half-millimetre cap refuses"
        );
        assert_eq!(
            choose_entry(&line, origin(), &[], 0.0, None),
            None,
            "the near end is free once nothing is printed"
        );
    }
}
