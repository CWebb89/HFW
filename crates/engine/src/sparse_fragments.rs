//! Short sparse remnants at the boundary of a solid deck over sparse fill.

use super::bead::{beads, Bead};
use hfw_kernel::V2;
use hfw_toolpath::PlannedLayer;
use hfw_walls::{Kind, Line};

impl Bead {
    /// A straight bridge footprint is convex. A whole interval is safe if its
    /// ends lie in the same footprint, or if it misses the fragment altogether.
    /// Subdivide ambiguous intervals; keep the fragment if still undecided.
    fn covered_above(self, above: Self, bridges: &[Self], depth: u8) -> bool {
        if !self.touches(above)
            || bridges
                .iter()
                .any(|b| b.reaches(above.a, above.radius) && b.reaches(above.b, above.radius))
        {
            return true;
        }
        if depth == 0 || above.a.dist(above.b) <= self.radius / 8.0 {
            return false;
        }
        let mid = (above.a + above.b) * 0.5;
        self.covered_above(Self { b: mid, ..above }, bridges, depth - 1)
            && self.covered_above(Self { a: mid, ..above }, bridges, depth - 1)
    }
}

fn redundant(index: usize, below: &[Line], here: &[Line], above: &[Line]) -> bool {
    let line = &here[index];
    if line.kind != Kind::Infill
        || line.closed
        || line.pts.len() != 2
        || line.flow != 1.0
        || line.width[0] != line.width[1]
        || line.width[0] <= 0.0
        || line.length() > 2.0 * line.width[0]
    {
        return false;
    }
    let fragment = beads(line).next().unwrap();
    if below.iter().flat_map(beads).any(|b| fragment.touches(b)) {
        return false;
    }

    let mut bridges = Vec::new();
    for (i, other) in here.iter().enumerate() {
        if i == index || !beads(other).any(|b| fragment.touches(b)) {
            continue;
        }
        if other.kind != Kind::InternalBridge
            || other.object != line.object
            || other.closed
            || other.pts.len() != 2
            || other.width[0] != other.width[1]
        {
            return false;
        }
        let bridge = beads(other).next().unwrap();
        if below
            .iter()
            .flat_map(beads)
            .filter(|b| bridge.crosses(*b))
            .nth(1)
            .is_none()
        {
            return false;
        }
        bridges.push(bridge);
    }

    for (i, bridge) in bridges.iter().enumerate() {
        for tip in [bridge.a, bridge.b] {
            if fragment.reaches(tip, bridge.radius)
                && !below
                    .iter()
                    .flat_map(beads)
                    .any(|b| b.reaches(tip, bridge.radius))
                && !bridges
                    .iter()
                    .enumerate()
                    .any(|(j, b)| j != i && b.reaches(tip, bridge.radius))
            {
                return false;
            }
        }
    }

    let reaches_end = |a: V2, b: V2| {
        bridges
            .iter()
            .any(|bridge| bridge.reaches(a, 0.0) && bridge.reaches(a + (b - a) * 0.25, 0.0))
    };
    bridges.len() >= 2
        && reaches_end(fragment.a, fragment.b)
        && reaches_end(fragment.b, fragment.a)
        && above.iter().flat_map(beads).all(|b| {
            fragment.covered_above(Bead { radius: 0.0, ..b }, &bridges, 16)
                && fragment.covered_above(b, &bridges, 16)
        })
}

/// Only discard a standalone stroke after row joining, with both neighbours
/// available. Never infer support from a model outline or from skipped layers.
pub(super) fn prune(layers: &mut [PlannedLayer]) {
    for k in 1..layers.len().saturating_sub(1) {
        let (lower, rest) = layers.split_at_mut(k);
        let (current, upper) = rest.split_first_mut().unwrap();
        let below = &lower[k - 1].paths;
        let above = &upper[0].paths;
        if below.is_empty()
            || above.is_empty()
            || !current.paths.iter().any(|p| p.kind == Kind::InternalBridge)
        {
            continue;
        }
        let paths = &mut current.paths;
        let remove: Vec<_> = (0..paths.len())
            .filter(|&i| redundant(i, below, paths, above))
            .collect();
        for i in remove.into_iter().rev() {
            paths.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(kind: Kind, a: (f64, f64), b: (f64, f64)) -> Line {
        Line {
            pts: vec![V2::new(a.0, a.1), V2::new(b.0, b.1)],
            width: vec![if kind == Kind::Infill { 0.357 } else { 0.4 }; 2],
            closed: false,
            kind,
            flow: 1.0,
            overhang: 0.0,
            object: 0,
        }
    }

    fn hull_corner() -> [PlannedLayer; 3] {
        use Kind::{Infill, InternalBridge, TopSolid};
        let layer = |paths| PlannedLayer {
            paths,
            ..Default::default()
        };
        [
            layer(vec![
                stroke(Infill, (179.312, 186.050), (166.650, 173.388)),
                stroke(Infill, (161.475, 164.850), (181.975, 185.350)),
                stroke(Infill, (184.450, 184.450), (164.550, 164.550)),
            ]),
            layer(vec![
                stroke(Infill, (179.350, 181.000), (179.713, 180.650)),
                stroke(InternalBridge, (172.250, 181.338), (179.350, 181.338)),
                stroke(InternalBridge, (179.350, 180.950), (172.350, 180.950)),
                stroke(InternalBridge, (172.350, 180.575), (180.650, 180.575)),
            ]),
            layer(vec![
                stroke(TopSolid, (169.150, 171.175), (179.350, 181.375)),
                stroke(TopSolid, (179.350, 180.863), (169.150, 170.663)),
                stroke(TopSolid, (169.150, 170.163), (179.638, 180.650)),
                stroke(TopSolid, (180.238, 180.750), (169.338, 169.850)),
            ]),
        ]
    }

    #[test]
    fn hull_layer_38_drops_only_the_isolated_diagonal() {
        let mut layers = hull_corner();
        let expected = layers[1].paths[1..].to_vec();
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), expected.len());
        for (actual, original) in layers[1].paths.iter().zip(expected) {
            assert_eq!(actual.kind, Kind::InternalBridge);
            assert_eq!(actual.pts, original.pts);
        }
    }

    #[test]
    fn keep_even_partial_support_and_same_layer_contacts() {
        for k in [0, 1] {
            let mut layers = hull_corner();
            layers[k]
                .paths
                .push(stroke(Kind::Infill, (179.5, 179.0), (179.5, 182.0)));
            prune(&mut layers);
            assert_eq!(layers[1].paths[0].kind, Kind::Infill);
        }
        let mut layers = hull_corner();
        layers[0]
            .paths
            .push(stroke(Kind::Infill, (179.0, 181.0), (178.0, 181.0)));
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 4);
    }

    #[test]
    fn keep_a_fragment_supporting_the_middle_of_an_upper_row() {
        let mut layers = hull_corner();
        layers[2]
            .paths
            .push(stroke(Kind::TopSolid, (179.54, 179.0), (179.54, 182.0)));
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 4);
    }

    #[test]
    fn keep_a_fragment_when_bridges_lack_coverage_or_backing() {
        let mut layers = hull_corner();
        layers[1].paths.pop();
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 3);
        let mut layers = hull_corner();
        layers[0].paths.remove(0);
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 4);
    }

    #[test]
    fn never_trim_combined_or_joined_infill() {
        let mut layers = hull_corner();
        let line = &mut layers[1].paths[0];
        line.flow = 2.0;
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 4);
        let line = &mut layers[1].paths[0];
        line.flow = 1.0;
        line.pts.insert(1, V2::new(179.53, 180.825));
        line.width.push(0.357);
        prune(&mut layers);
        assert_eq!(layers[1].paths.len(), 4);
    }
}
