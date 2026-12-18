//! Repair an interrupted patch after greedy ordering, without depositing a link.
use super::{crosses, Feature, Neighbour, Path, Row, V2};
use crate::writer::snap_coordinate;
use hfw_config::PrinterConfig;

const MAX_SPAN: usize = 192;
const RETURN_WINDOW: usize = 32;
const MAX_SOLIDS: usize = 4;
const MAX_BREAKS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Visit {
    index: usize,
    reverse: bool,
}

impl Visit {
    fn forward(index: usize) -> Self {
        Self {
            index,
            reverse: false,
        }
    }
    fn flipped(self) -> Self {
        Self {
            reverse: !self.reverse,
            ..self
        }
    }

    fn point(self, paths: &[Path], exit: bool) -> V2 {
        let p = &paths[self.index];
        if !p.closed && (exit ^ self.reverse) {
            *p.pts.last().unwrap()
        } else {
            p.pts[0]
        }
    }
}

fn reversed(block: &[Visit]) -> Vec<Visit> {
    block.iter().rev().map(|v| v.flipped()).collect()
}

/// Each state is a row and its entry side. At a fork it is the exit on
/// that side, not the far end across the patch, that needs a unique turn.
fn patches(paths: &[Path], limit: f64) -> Vec<Vec<Visit>> {
    let rows: Vec<_> = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Row::straight(i, p))
        .collect();
    let mut next = vec![Neighbour::None; 2 * rows.len()];
    let mut prev = next.clone();
    for (i, &a) in rows.iter().enumerate() {
        for (j, &b) in rows.iter().enumerate() {
            if !b.follows(a, 1e-3) || paths[a.index].flow != paths[b.index].flow {
                continue;
            }
            for side in 0..2 {
                let gap = a.ends[side].dist(b.ends[side]);
                if gap <= 1.5 * a.width && gap < limit {
                    let from = 2 * i + (1 - side);
                    let to = 2 * j + side;
                    next[from].add(to);
                    prev[to].add(from);
                }
            }
        }
    }
    let mut result = Vec::new();
    let mut seen = vec![false; next.len()];
    for (root, incoming) in prev.iter().enumerate() {
        if matches!(*incoming,Neighbour::One(i) if matches!(next[i],Neighbour::One(_))) {
            continue;
        }
        let mut state = root;
        let mut block = Vec::new();
        while !seen[state] {
            seen[state] = true;
            let row = rows[state / 2];
            let index = row.index;
            block.push(Visit {
                index,
                reverse: paths[index].pts[0] != row.ends[state % 2],
            });
            let Neighbour::One(j) = next[state] else {
                break;
            };
            if !matches!(prev[j], Neighbour::One(_)) {
                break;
            }
            state = j;
        }
        if block.len() >= 3 {
            result.push(block);
        }
    }
    result
}

struct Window<'a> {
    paths: &'a [Path],
    walls: &'a [(V2, V2)],
    snapped_walls: &'a [(V2, V2)],
    cfg: &'a PrinterConfig,
}

#[derive(Default)]
struct Cost {
    travel: f64,
    snapped: f64,
    long: usize,
}

fn snap(p: V2, cfg: &PrinterConfig) -> V2 {
    V2::new(
        snap_coordinate(p.x, cfg.gcode_resolution),
        snap_coordinate(p.y, cfg.gcode_resolution),
    )
}

impl Window<'_> {
    fn leg(&self, a: Visit, b: Visit) -> (V2, V2) {
        (a.point(self.paths, true), b.point(self.paths, false))
    }

    fn cost(&self, route: &[Visit]) -> Cost {
        let mut cost = Cost::default();
        for pair in route.windows(2) {
            let (a, b) = self.leg(pair[0], pair[1]);
            let d = snap(a, self.cfg).dist(snap(b, self.cfg));
            let limit = if pair
                .iter()
                .all(|v| self.paths[v.index].feature == Feature::Solid)
            {
                self.cfg.infill_retract_min_travel
            } else {
                self.cfg.retract_min_travel
            };
            cost.travel += a.dist(b);
            cost.snapped += d;
            cost.long += usize::from(d > limit);
        }
        cost
    }

    fn clear(&self, route: &[Visit]) -> bool {
        route.windows(2).all(|w| {
            if !w[0].reverse && !w[1].reverse && w[0].index + 1 == w[1].index {
                return true;
            }
            let (a, b) = self.leg(w[0], w[1]);
            !crosses(a, b, self.walls)
                && !crosses(snap(a, self.cfg), snap(b, self.cfg), self.snapped_walls)
        })
    }

    fn alternatives(&self, patch: &[Visit], best: &mut Change) {
        let mut ids: Vec<_> = patch.iter().map(|v| v.index).collect();
        ids.sort_unstable();
        let lo = ids[0];
        let hi = *ids.last().unwrap();
        if lo == 0 || hi + 1 == self.paths.len() || hi - lo > MAX_SPAN || hi - lo + 1 == ids.len() {
            return;
        }
        if ids.windows(2).filter(|pair| pair[0] + 1 != pair[1]).count() > MAX_BREAKS {
            return;
        }
        let begin = lo.saturating_sub(RETURN_WINDOW);
        let end = (hi + RETURN_WINDOW + 1).min(self.paths.len());
        let original: Vec<_> = (begin..end).map(Visit::forward).collect();
        let base = self.cost(&original);
        let member = |i| ids.binary_search(&i).is_ok();
        for &i in &ids {
            for j in [i - 1, i + 1] {
                if member(j) || Row::straight(j, &self.paths[j]).is_none() {
                    continue;
                }
                let (a, b) = self.leg(Visit::forward(i.min(j)), Visit::forward(i.max(j)));
                if a.dist(b) <= 1.5 * self.paths[i].width[0] {
                    return;
                }
            }
        }
        let gaps = ids
            .windows(2)
            .map(|pair| pair[0] + 1..pair[1])
            .filter(|gap| {
                (1..=MAX_SOLIDS).contains(&gap.len())
                    && self.paths[gap.clone()].iter().all(|p| {
                        p.feature == Feature::Solid
                            && !p.closed
                            && p.width.windows(2).all(|w| w[0] == w[1])
                    })
            });
        let reversed_patch = reversed(patch);
        for gap in std::iter::once(0..0).chain(gaps) {
            let solids: Vec<_> = gap.clone().map(Visit::forward).collect();
            let back = reversed(&solids);
            let rest: Vec<_> = original
                .iter()
                .copied()
                .filter(|v| !member(v.index) && !gap.contains(&v.index))
                .collect();
            for pos in 1..rest.len() {
                if !member(rest[pos - 1].index + 1) {
                    continue;
                }
                for order in [patch, &reversed_patch] {
                    let mut candidate = rest.clone();
                    candidate.splice(pos..pos, order.iter().copied());
                    if solids.is_empty() {
                        self.consider(&base, &candidate, best);
                        continue;
                    }
                    self.place_solids(
                        &base,
                        &mut candidate,
                        pos..pos + order.len(),
                        [&solids, &back],
                        best,
                    );
                }
            }
        }
    }

    /// Insert only on an existing long travel outside the repaired patch.
    fn place_solids(
        &self,
        base: &Cost,
        candidate: &mut Vec<Visit>,
        patch: std::ops::Range<usize>,
        directions: [&[Visit]; 2],
        best: &mut Change,
    ) {
        for at in 1..candidate.len() {
            let a = candidate[at - 1];
            let b = candidate[at];
            if patch.contains(&(at - 1)) || patch.contains(&at) || a.index + 1 != b.index {
                continue;
            }
            if self.paths[a.index].feature == Feature::TopSolid
                && self.paths[b.index].feature == Feature::TopSolid
            {
                continue;
            }
            let (from, to) = self.leg(a, b);
            if from.dist(to) <= self.cfg.retract_min_travel {
                continue;
            }
            for insert in directions {
                candidate.splice(at..at, insert.iter().copied());
                self.consider(base, candidate, best);
                candidate.drain(at..at + insert.len());
            }
        }
    }

    fn consider(&self, base: &Cost, route: &[Visit], best: &mut Change) {
        let cost = self.cost(route);
        let saved = base.travel - cost.travel;
        if saved > best.saved + 1e-9
            && cost.snapped <= base.snapped + 1e-9
            && cost.long <= base.long
            && self.clear(route)
        {
            best.saved = saved;
            best.route = route.to_vec();
        }
    }
}

#[derive(Default)]
struct Change {
    route: Vec<Visit>,
    saved: f64,
}

/// Keep both boundary paths fixed so that neighbouring ranks and layer
/// entries see exactly the same endpoints. Apply at most one repair per rank.
pub(in crate::writer) fn compact(
    paths: &mut [Path],
    walls: &[(V2, V2)],
    cfg: &PrinterConfig,
) -> f64 {
    if cfg.wipe
        || cfg.travel_lift_before_obstacle
        || cfg.only_retract_when_crossing_perimeters
        || paths.len() < 5
        || paths.iter().any(|p| {
            p.object != paths[0].object
                || p.rank != paths[0].rank
                || !matches!(p.feature, Feature::Solid | Feature::TopSolid)
        })
    {
        return 0.0;
    }
    let patches = patches(paths, cfg.retract_min_travel);
    if patches.is_empty() {
        return 0.0;
    }
    let snapped_walls: Vec<_> = walls
        .iter()
        .map(|&(a, b)| (snap(a, cfg), snap(b, cfg)))
        .collect();
    let window = Window {
        paths,
        walls,
        snapped_walls: &snapped_walls,
        cfg,
    };
    let mut best = Change::default();
    for patch in patches {
        window.alternatives(&patch, &mut best);
    }
    if let Some(first) = best.route.first() {
        let begin = first.index;
        let mut indices: Vec<_> = (begin..begin + best.route.len()).collect();
        for (i, v) in best.route.iter().enumerate() {
            let j = i + indices[i..].iter().position(|&k| k == v.index).unwrap();
            indices.swap(i, j);
            paths.swap(begin + i, begin + j);
            if v.reverse {
                paths[begin + i].pts.reverse();
                paths[begin + i].width.reverse();
            }
        }
    }
    best.saved
}
