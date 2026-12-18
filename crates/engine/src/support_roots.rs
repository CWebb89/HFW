//! A nonempty support mask does not mean that a sparse row has a base.

use super::bead::{beads, Bead};
use hfw_support::{Style, SupportParams};
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

fn support(path: &Line) -> bool {
    matches!(path.kind, Kind::Support | Kind::SupportInterface)
}

fn landing<'a>(lower: &'a [PlannedLayer], p: &SupportParams) -> Option<&'a PlannedLayer> {
    if p.on_build_plate_only {
        return None;
    }
    let mut gap = if p.style == Style::Normal {
        p.bottom_contact_distance
    } else {
        0.0
    };
    for layer in lower.iter().rev() {
        if gap <= 1e-9 {
            return Some(layer);
        }
        gap -= layer.height();
    }
    None
}

/// Allow for both XY coordinates rounding at both ends of the contact.
fn anchored(line: &Line, base: &[Bead]) -> bool {
    const XY_ROUNDING_ALLOWANCE: f64 = 0.002;
    beads(line).any(|mut bead| {
        bead.radius = (bead.radius - XY_ROUNDING_ALLOWANCE).max(0.0);
        base.iter().any(|&other| bead.touches(other))
    })
}

/// Check each path against retained paths only, starting at the bed.
pub(super) fn prune(layers: &mut [PlannedLayer], p: &SupportParams) -> usize {
    let mut dropped = 0;
    for k in 1..layers.len() {
        let (lower, rest) = layers.split_at_mut(k);
        let layer = &mut rest[0];
        if !layer.paths.iter().any(support) {
            continue;
        }
        let below: Vec<_> = lower[k - 1]
            .paths
            .iter()
            .filter(|l| support(l))
            .flat_map(beads)
            .collect();
        let mut part = None;
        let count = layer.paths.len();
        layer.paths.retain(|line| {
            if !support(line) || anchored(line, &below) {
                return true;
            }
            let material = part.get_or_insert_with(|| {
                landing(lower, p)
                    .into_iter()
                    .flat_map(|l| &l.paths)
                    .filter(|l| !support(l) && !matches!(l.kind, Kind::Brim | Kind::Ironing))
                    .flat_map(beads)
                    .collect::<Vec<_>>()
            });
            anchored(line, material)
        });
        if layer.paths.len() != count {
            dropped += count - layer.paths.len();
            layer.recount();
        }
    }
    dropped
}
