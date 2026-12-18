//! Short non-extruding turns between neighbouring rectilinear top rows.
use super::{crosses, Feature, Path, V2};

mod refine;
pub(super) use refine::compact;

pub(super) enum Run {
    Single(Path),
    Rows { paths: Vec<Path>, either_side: bool },
}

impl Run {
    pub fn head(&self) -> &Path {
        match self {
            Self::Single(p) => p,
            Self::Rows { paths, .. } => &paths[0],
        }
    }

    pub fn end(&self) -> V2 {
        let last = match self {
            Self::Single(p) => p,
            Self::Rows { paths, .. } => paths.last().unwrap(),
        };
        last.pts[last.pts.len() - 1]
    }

    pub fn entry(&self, pos: V2, reverse: bool) -> V2 {
        let at = if reverse {
            self.end()
        } else {
            self.head().pts[0]
        };
        if let Self::Rows {
            paths,
            either_side: true,
        } = self
        {
            let other = if reverse {
                paths.last().unwrap().pts[0]
            } else {
                paths[0].pts[1]
            };
            if other.dist(pos) < at.dist(pos) {
                return other;
            }
        }
        at
    }
}

#[derive(Clone, Copy)]
struct Row {
    index: usize,
    ends: [V2; 2],
    axis: V2,
    width: f64,
}

impl Row {
    fn new(index: usize, p: &Path) -> Option<Self> {
        let row = Self::straight(index, p)?;
        (p.pts.len() == 2 && row.ends[0].dist(row.ends[1]) >= 2.0 * row.width).then_some(row)
    }

    fn straight(index: usize, p: &Path) -> Option<Self> {
        if p.feature != Feature::TopSolid
            || p.closed
            || p.pts.len() < 2
            || p.width.len() != p.pts.len()
            || p.width[0] <= 0.0
            || p.width.iter().any(|w| *w != p.width[0])
        {
            return None;
        }
        let mut ends = [p.pts[0], *p.pts.last()?];
        let delta = ends[1] - ends[0];
        if delta.len() < p.width[0]
            || (p.pts.len() > 2
                && (p.pts.windows(2).any(|w| delta.dot(w[1] - w[0]) <= 0.0)
                    || p.pts
                        .iter()
                        .any(|q| delta.norm().cross(*q - ends[0]).abs() > 0.02 * p.width[0])))
        {
            return None;
        }
        if delta.x < -1e-9 || (delta.x.abs() <= 1e-9 && delta.y < 0.0) {
            ends.swap(0, 1);
        }
        Some(Self {
            index,
            ends,
            axis: (ends[1] - ends[0]).norm(),
            width: p.width[0],
        })
    }

    fn follows(self, a: Self, axis_tolerance: f64) -> bool {
        let pitch = a.axis.cross(self.ends[0] - a.ends[0]);
        self.width == a.width
            && (0.75 * a.width..=1.05 * a.width).contains(&pitch)
            && (self.axis - a.axis).len2() < axis_tolerance * axis_tolerance
            && a.axis.dot(self.ends[1] - a.ends[0]) >= a.width
            && a.axis.dot(a.ends[1] - self.ends[0]) >= a.width
    }
}

#[derive(Default, Clone, Copy)]
enum Neighbour {
    #[default]
    None,
    One(usize),
    Split,
}

impl Neighbour {
    fn add(&mut self, i: usize) {
        *self = if matches!(self, Self::None) {
            Self::One(i)
        } else {
            Self::Split
        };
    }
}

/// A split or merge ends the run. Never choose between branches around a hole.
fn neighbours(rows: &[Row], paths: &[Path]) -> Vec<Option<usize>> {
    let mut next = vec![Neighbour::None; rows.len()];
    let mut prev = next.clone();
    for (i, &a) in rows.iter().enumerate() {
        for (j, &b) in rows.iter().enumerate() {
            if b.follows(a, 1e-6)
                && paths[a.index].object == paths[b.index].object
                && paths[a.index].flow == paths[b.index].flow
            {
                next[i].add(j);
                prev[j].add(i);
            }
        }
    }
    next.into_iter()
        .map(|n| match n {
            Neighbour::One(j) if matches!(prev[j], Neighbour::One(_)) => Some(j),
            _ => None,
        })
        .collect()
}

/// Track both possible starting directions until neither can continue.
/// A shorter turn breaks a tie between equally long runs.
fn chain(
    start: usize,
    rows: &[Row],
    next: &[Option<usize>],
    walls: &[(V2, V2)],
    limit: f64,
) -> (Vec<usize>, usize, bool) {
    let mut chain = vec![start];
    let mut cost = [0.0; 2];
    let mut i = start;
    while let Some(j) = next[i] {
        let mut trial = [f64::INFINITY; 2];
        for entry in 0..2 {
            let side = entry ^ (chain.len() % 2);
            let a = rows[i].ends[side];
            let b = rows[j].ends[side];
            let d = a.dist(b);
            if cost[entry] < f64::INFINITY
                && d <= 1.5 * rows[i].width
                && d < limit
                && !crosses(a, b, walls)
                && !crosses(b, a, walls)
            {
                trial[entry] = cost[entry] + d;
            }
        }
        if trial.iter().all(|c| c.is_infinite()) {
            break;
        }
        cost = trial;
        chain.push(j);
        i = j;
    }
    (
        chain,
        usize::from(cost[1] < cost[0]),
        cost.iter().all(|v| v.is_finite()),
    )
}

pub(super) fn group(paths: Vec<Path>, walls: &[(V2, V2)], limit: f64) -> Vec<Run> {
    let rows: Vec<_> = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Row::new(i, p))
        .collect();
    if rows.len() < 2 {
        return paths.into_iter().map(Run::Single).collect();
    }
    let next = neighbours(&rows, &paths);
    let mut has_prev = vec![false; rows.len()];
    for &j in next.iter().flatten() {
        has_prev[j] = true;
    }
    let mut slots: Vec<_> = paths.into_iter().map(Some).collect();
    let mut runs = Vec::new();
    for (root, &skip) in has_prev.iter().enumerate() {
        if skip {
            continue;
        }
        let mut cursor = Some(root);
        while let Some(i) = cursor {
            let (ids, entry, either_side) = chain(i, &rows, &next, walls, limit);
            cursor = next[*ids.last().unwrap()];
            if ids.len() < 2 {
                continue;
            }
            let members = ids.into_iter().enumerate().map(|(k, j)| {
                let row = rows[j];
                let mut p = slots[row.index].take().unwrap();
                if p.pts[0] != row.ends[entry ^ (k % 2)] {
                    p.pts.reverse();
                    p.width.reverse();
                }
                p
            });
            runs.push((
                rows[i].index,
                Run::Rows {
                    paths: members.collect(),
                    either_side,
                },
            ));
        }
    }
    runs.extend(
        slots
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| p.map(|p| (i, Run::Single(p)))),
    );
    runs.sort_unstable_by_key(|(i, _)| *i);
    runs.into_iter().map(|(_, run)| run).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::{emit, order};
    use hfw_config::{PrinterConfig, Seam};

    fn row(y: f64) -> Path {
        Path {
            pts: vec![V2::new(0.0, y), V2::new(10.0, y)],
            width: vec![0.4; 2],
            closed: false,
            feature: Feature::TopSolid,
            rank: 4,
            span: 0.0,
            flow: 0.95,
            overhang: 0.0,
            hole: false,
            object: 0,
        }
    }

    fn plan(paths: Vec<Path>, mut pos: V2, pattern: &str) -> (Vec<Path>, V2, f64) {
        let cfg = PrinterConfig {
            top_fill_pattern: pattern.into(),
            avoid_crossing_perimeters: false,
            retract_min_travel: 1.5,
            seam: Seam::Nearest,
            ..PrinterConfig::default()
        };
        let mut out = Vec::new();
        let mut travel = 0.0;
        emit(paths, &mut out, &mut pos, &mut travel, &cfg, &[]);
        (out, pos, travel)
    }

    fn solid(start: (f64, f64), end: (f64, f64)) -> Path {
        let mut p = row(0.0);
        p.feature = Feature::Solid;
        p.pts = vec![V2::new(start.0, start.1), V2::new(end.0, end.1)];
        p
    }

    fn interrupted() -> Vec<Path> {
        let mut middle = row(0.36);
        middle.pts.insert(1, V2::new(4.0, 0.36));
        middle.width.push(0.4);
        vec![
            solid((-1.0, 0.0), (0.0, 0.0)),
            row(0.0),
            solid((18.0, 2.0), (15.0, 2.0)),
            solid((14.0, 2.0), (11.0, 2.0)),
            middle,
            row(0.72),
            solid((10.0, 1.0), (10.0, 2.0)),
            solid((19.0, 2.0), (20.0, 2.0)),
        ]
    }

    #[test]
    fn compact_returns_solid_pair_on_an_existing_travel() {
        let original = interrupted();
        let mut p = original.clone();
        let travel = |paths: &[Path]| {
            paths
                .windows(2)
                .map(|pair| pair[0].pts.last().unwrap().dist(pair[1].pts[0]))
                .sum::<f64>()
        };
        let cfg = PrinterConfig {
            retract_min_travel: 1.5,
            infill_retract_min_travel: 1.5,
            ..PrinterConfig::default()
        };
        let saved = compact(&mut p, &[], &cfg);
        assert!(saved > 0.0);
        assert!((travel(&original) - travel(&p) - saved).abs() < 1e-9);
        for (path, (idx, rev)) in p.iter().zip([
            (0, false),
            (1, false),
            (4, true),
            (5, false),
            (6, false),
            (3, true),
            (2, true),
            (7, false),
        ]) {
            let mut expected = original[idx].clone();
            if rev {
                expected.pts.reverse();
            }
            assert_eq!(path.pts, expected.pts);
            assert_eq!(path.width, expected.width);
            assert_eq!(path.feature, expected.feature);
            assert_eq!(path.flow, expected.flow);
        }
        assert!(p
            .windows(2)
            .all(|pair| pair[0].pts.last().unwrap().dist(pair[1].pts[0]) < 1.5));
        let mut again = original;
        assert_eq!(compact(&mut again, &[], &cfg), saved);
        assert!(p.iter().zip(again).all(|(a, b)| a.pts == b.pts));
    }

    #[test]
    fn compact_rejects_a_shortcut_that_adds_a_solid_retraction() {
        let mut middle = row(0.36);
        middle.pts.reverse();
        let mut paths = vec![
            solid((-1.0, 0.0), (0.0, 0.0)),
            row(0.0),
            solid((10.0, 1.0), (9.0, 1.0)),
            middle,
            row(0.72),
            solid((11.0, 1.0), (12.0, 1.0)),
        ];
        let mut cfg = PrinterConfig {
            retract_min_travel: 1.5,
            infill_retract_min_travel: 1.5,
            ..PrinterConfig::default()
        };
        assert_eq!(compact(&mut paths, &[], &cfg), 0.0);
        cfg.infill_retract_min_travel = 2.5;
        assert!(compact(&mut paths, &[], &cfg) > 0.5);
        assert_eq!(paths[4].feature, Feature::Solid);
    }

    #[test]
    fn compact_keeps_an_interruption_that_costs_less_than_moving_it() {
        let mut middle = row(0.36);
        middle.pts.reverse();
        let mut paths = vec![
            solid((-1.0, 0.0), (0.0, 0.0)),
            row(0.0),
            solid((10.0, 0.1), (10.0, 0.25)),
            middle,
            row(0.72),
            solid((10.0, 0.8), (11.0, 1.0)),
        ];
        let cfg = PrinterConfig {
            retract_min_travel: 50.0,
            infill_retract_min_travel: 50.0,
            ..PrinterConfig::default()
        };
        assert_eq!(compact(&mut paths, &[], &cfg), 0.0);
        assert_eq!(paths[2].feature, Feature::Solid);
    }

    #[test]
    fn compact_respects_wall_rank_object_and_bent_stroke_boundaries() {
        let cfg = PrinterConfig {
            retract_min_travel: 1.5,
            ..PrinterConfig::default()
        };
        for k in 0..4 {
            let mut p = interrupted();
            let mut walls = Vec::new();
            match k {
                0 => walls.push((V2::new(-1.0, 0.18), V2::new(11.0, 0.18))),
                1 => p[3].rank += 1,
                2 => p[3].object += 1,
                _ => p[4].pts[1].y += 0.25,
            }
            let original = p.clone();
            assert_eq!(compact(&mut p, &walls, &cfg), 0.0);
            assert!(p.iter().zip(original).all(|(a, b)| a.pts == b.pts));
        }
    }

    #[test]
    fn top_rows_finish_before_a_closer_internal_path() {
        let mut solid = row(0.19);
        solid.feature = Feature::Solid;
        solid.pts[1].x = 9.99;
        let paths = vec![row(0.72), solid, row(0.0), row(0.36)];
        let start = V2::ZERO;
        let (before, _, _) = order(paths.clone(), start, Seam::Nearest, &[]);
        assert_eq!(before[1].feature, Feature::Solid);
        let (other, _, _) = plan(paths.clone(), start, "monotonic");
        assert_eq!(other[1].feature, Feature::Solid);
        let (after, end, travel) = plan(paths.clone(), start, "rectilinear");
        assert_eq!(after.len(), 4);
        assert_eq!(after[3].feature, Feature::Solid);
        for (i, p) in after[..3].iter().enumerate() {
            let mut expected = row(i as f64 * 0.36);
            if i == 1 {
                expected.pts.reverse();
            }
            assert_eq!(p.pts, expected.pts);
            assert_eq!(p.width, expected.width);
            assert_eq!(p.flow, expected.flow);
        }
        assert_eq!(end, V2::new(0.0, 0.19));
        assert!((travel - (0.72 + 0.53_f64.hypot(0.01))).abs() < 1e-9);
        let (again, _, _) = plan(paths, start, "rectilinear");
        assert!(after.iter().zip(again).all(|(a, b)| a.pts == b.pts));
    }

    #[test]
    fn top_rows_choose_the_only_short_switchback_in_both_directions() {
        let mut first = row(0.0);
        first.pts[1].x = 12.0;
        let mut last = row(0.72);
        last.pts[0].x = 2.0;
        let paths = vec![last, row(0.36), first];
        for (start, end) in [
            (V2::new(12.0, 0.0), V2::new(2.0, 0.72)),
            (V2::new(2.0, 0.72), V2::new(12.0, 0.0)),
        ] {
            let (out, exit, travel) = plan(paths.clone(), start, "rectilinear");
            assert_eq!(out[0].pts[0], start);
            assert_eq!(exit, end);
            assert!((travel - 0.72).abs() < 1e-9);
            assert!(out.windows(2).all(|p| p[0].pts[1].dist(p[1].pts[0]) < 1.5));
        }
    }

    #[test]
    fn top_rows_diagonal_band_has_short_turns_from_either_end() {
        let mut rows = Vec::new();
        for i in 0..18 {
            let mut p = row(0.0);
            let offset = i as f64 * 0.505;
            p.pts = [V2::new(offset, 16.0), V2::new(16.0, offset)].to_vec();
            if i % 3 == 0 {
                p.pts.reverse();
            }
            rows.push(p);
        }
        let mut shuffled = rows.clone();
        shuffled.rotate_left(7);
        shuffled.reverse();
        for reverse in [false, true] {
            let start = if reverse {
                V2::new(16.0, 17.0 * 0.505)
            } else {
                V2::new(0.0, 16.0)
            };
            let (out, exit, travel) = plan(shuffled.clone(), start, "rectilinear");
            assert_eq!(out.len(), rows.len());
            assert_eq!(out[0].pts[0], start);
            assert_eq!(exit, out.last().unwrap().pts[1]);
            for (i, p) in out.iter().enumerate() {
                let original = &rows[if reverse { 17 - i } else { i }];
                assert!(p.pts == original.pts || p.pts.iter().eq(original.pts.iter().rev()));
                assert_eq!(p.width, original.width);
                assert_eq!(p.flow, original.flow);
            }
            assert!((travel - 17.0 * 0.505).abs() < 1e-9);
            assert!(out.windows(2).all(|p| p[0].pts[1].dist(p[1].pts[0]) < 1.5));
        }
    }

    #[test]
    fn top_rows_do_not_force_turns_across_boundaries() {
        let pair = vec![row(0.0), row(0.36)];
        let wall = [(V2::new(-1.0, 0.2), V2::new(11.0, 0.2))];
        assert_eq!(group(pair.clone(), &wall, 1.5).len(), 2);
        assert_eq!(group(pair.clone(), &[], 0.3).len(), 2);
        for k in 0..7 {
            let mut p = pair.clone();
            match k {
                0 => p[1].object = 1,
                1 => p[1].flow = 1.0,
                2 => p[1].closed = true,
                3 => p[1].width[1] = 0.45,
                4 => p[1] = row(0.72),
                5 => p[1].pts[1].y += 0.1,
                _ => {
                    p[1].pts.push(V2::new(10.0, 0.72));
                    p[1].width.push(0.4);
                }
            }
            assert_eq!(group(p, &[], 1.5).len(), 2);
        }
        let mut split = pair;
        split[1].pts[1].x = 4.0;
        let mut other = row(0.36);
        other.pts[0].x = 6.0;
        split.push(other);
        assert_eq!(group(split, &[], 1.5).len(), 3);
    }
}
