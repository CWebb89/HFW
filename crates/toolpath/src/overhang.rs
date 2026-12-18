//! Local wall support against the preceding model cross-section.

use hfw_kernel::{RegionIndex, V2};

/// One interval of an edge with the same unsupported share of bead width.
/// The interval runs from `start` to `end` as fractions of the edge length.
pub struct Span {
    /// Index of the edge's first vertex.
    pub edge: usize,
    /// First fraction, inclusive.
    pub start: f64,
    /// Last fraction, exclusive.
    pub end: f64,
    /// Unsupported width, in quarters of the local bead.
    pub air: f64,
}

/// Probe the centre of each quarter across the bead at intervals no longer
/// than 0.1 mm. Coalesce equal neighbours; only a change needs a new move.
/// The closing edge ends at vertex zero, not at a repeated copy of it.
pub fn visit(
    below: &RegionIndex,
    pts: &[V2],
    widths: &[f64],
    closed: bool,
    mut emit: impl FnMut(Span),
) {
    let n = pts.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    for edge in 0..edges {
        let next = (edge + 1) % n;
        let (a, b) = (pts[edge], pts[next]);
        let normal = (b - a).norm().perp();
        let steps = (a.dist(b) / 0.1).ceil().max(1.) as usize;
        let mut start = 0.;
        let mut air = 0.;
        for i in 0..steps {
            let t = (i as f64 + 0.5) / steps as f64;
            let mid = a.lerp(b, t);
            let width = widths[edge] + (widths[next] - widths[edge]) * t;
            let outside = [-0.375, -0.125, 0.125, 0.375]
                .into_iter()
                .filter(|offset| !below.contains(mid + normal * (offset * width)))
                .count();
            let share = outside as f64 / 4.;
            if i > 0 && share != air {
                let end = i as f64 / steps as f64;
                emit(Span {
                    edge,
                    start,
                    end,
                    air,
                });
                start = end;
            }
            air = share;
        }
        emit(Span {
            edge,
            start,
            end: 1.,
            air,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_quarter_of_bead_width_counts_in_either_direction() {
        let below = RegionIndex::new(&[vec![
            V2::new(-1., 0.),
            V2::new(11., 0.),
            V2::new(11., 2.),
            V2::new(-1., 2.),
        ]]);
        for (y, expected) in [(0.2, 0.), (0.1, 0.25), (0., 0.5), (-0.1, 0.75), (-0.2, 1.)] {
            let mut pts = [V2::new(0., y), V2::new(10., y)];
            for _ in 0..2 {
                let mut spans = Vec::new();
                visit(&below, &pts, &[0.4; 2], false, |s| {
                    spans.push((s.start, s.end, s.air))
                });
                assert_eq!(spans, [(0., 1., expected)]);
                pts.reverse();
            }
        }
    }
}
