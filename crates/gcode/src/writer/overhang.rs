//! Keep a single seam and travel decision while changing feed and fan within a wall.

use super::{is_perimeter, snap_coordinate, Path, PrinterConfig, Scarved};
use hfw_kernel::{RegionIndex, V2};
use hfw_toolpath::{overhang::visit, PlannedLayer};
use std::collections::HashMap;

/// Plate order may interleave layers from several objects.
#[derive(Default)]
pub(super) struct Previous<'a>(HashMap<u16, &'a PlannedLayer>);

impl<'a> Previous<'a> {
    pub(super) fn advance(
        &mut self,
        layer: &'a PlannedLayer,
        cfg: &PrinterConfig,
        offset: V2,
    ) -> Option<RegionIndex> {
        if !cfg.overhangs || !(cfg.dynamic_overhang_speeds || cfg.dynamic_fan_speeds) {
            return None;
        }
        let object = layer.paths.first()?.object;
        let prev = self.0.insert(object, layer)?;
        if layer.first
            || layer.vase
            || (prev.print_z - layer.bottom_z).abs() > 1e-6
            || prev.reference.is_empty()
        {
            return None;
        }
        let rings: Vec<Vec<V2>> = prev
            .reference
            .iter()
            .map(|ring| ring.iter().map(|p| *p + offset).collect())
            .collect();
        Some(RegionIndex::new(&rings))
    }
}

/// Distance at each speed and fan setting, from supported to fully in air.
/// Only walls with a measured overhang need a local profile.
pub(super) fn lengths(
    path: &Path,
    below: Option<&RegionIndex>,
    curled: &mut Vec<Vec<V2>>,
) -> Option<[f64; 5]> {
    if path.overhang <= 0. || !is_perimeter(path.feature) {
        return None;
    }
    let mut lengths = [0.; 5];
    visit(below?, &path.pts, &path.width, path.closed, |span| {
        let i = span.edge;
        let j = (i + 1) % path.pts.len();
        let a = path.pts[i].lerp(path.pts[j], span.start);
        let b = path.pts[i].lerp(path.pts[j], span.end);
        lengths[rung(span.air)] += a.dist(b);
        if span.air > 0. {
            obstacle(curled, a, b, path.width[i]);
        }
    });
    Some(lengths)
}

pub(super) fn obstacle(out: &mut Vec<Vec<V2>>, a: V2, b: V2, width: f64) {
    let d = b - a;
    if d.len2() >= 1e-12 {
        let off = d.perp().norm() * (0.5 * width);
        out.push(vec![a + off, b + off, b - off, a - off]);
    }
}

pub(super) fn rung(air: f64) -> usize {
    (air * 4.) as usize
}

/// Re-evaluate in emission order after entry, scarf, gap and direction changes.
/// Insert only transitions, interpolating both the width and the scarf ramp.
pub(super) fn split(
    below: &RegionIndex,
    bead: &mut Scarved,
    closed: bool,
    resolution: f64,
) -> Vec<f64> {
    let mut pts = Vec::new();
    let mut width = Vec::new();
    let mut flow = Vec::new();
    let mut air = Vec::new();
    let n = bead.pts.len();
    visit(below, &bead.pts, &bead.width, closed, |span| {
        let i = span.edge;
        let j = (i + 1) % n;
        let t = span.start;
        let p = bead.pts[i].lerp(bead.pts[j], t);
        let p = V2::new(
            snap_coordinate(p.x, resolution),
            snap_coordinate(p.y, resolution),
        );
        pts.push(p);
        width.push(bead.width[i] + (bead.width[j] - bead.width[i]) * t);
        flow.push(bead.flow[i] + (bead.flow[j] - bead.flow[i]) * t);
        air.push(span.air);
    });
    if !closed {
        pts.push(bead.pts[n - 1]);
        width.push(bead.width[n - 1]);
        flow.push(bead.flow[n - 1]);
    }
    *bead = Scarved { pts, width, flow };
    air
}
