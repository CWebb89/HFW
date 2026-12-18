//! Share a solid path with the internal bridge family without printing it twice.

use super::{Kind, Line, SkinGrid, V2};

pub(super) fn replace_solids(
    lines: &mut Vec<Line>,
    grid: &SkinGrid,
    mask: &[u64],
    rows: &[Line],
    pitch: f64,
) {
    let owned = row_cells(grid, mask, rows, pitch);
    let original = std::mem::take(lines);
    lines.reserve(original.len());
    for line in original {
        if matches!(line.kind, Kind::Solid | Kind::TopSolid) && line.pts.len() >= 2 {
            keep_unbridged(line, grid, &owned, lines);
        } else {
            lines.push(line);
        }
    }
}

/// Walk between consecutive half-cell boundaries, matching SkinGrid's nearest
/// sample convention. A long edge can enter and leave the mask many times.
fn walk(grid: &SkinGrid, a: V2, b: V2, mut visit: impl FnMut(f64, f64, Option<usize>)) {
    let g = grid.grid;
    let axis = |start: f64, delta: f64| {
        if delta == 0.0 {
            return (f64::INFINITY, f64::INFINITY);
        }
        let cell = (start / g.h).round();
        let edge = (cell + 0.5 * delta.signum()) * g.h;
        ((edge - start) / delta, g.h / delta.abs())
    };
    let d = b - a;
    let (mut x, dx) = axis(a.x - g.origin.x, d.x);
    let (mut y, dy) = axis(a.y - g.origin.y, d.y);
    let mut start = 0.0;
    while start < 1.0 {
        let end = x.min(y).min(1.0);
        if end - start > 1e-12 {
            visit(start, end, grid.cell(a + d * (0.5 * (start + end))));
        }
        start = end.max(start);
        if x <= end {
            x += dx;
        }
        if y <= end {
            y += dy;
        }
    }
}

/// A candidate mask can include islands too short for even one row. Seed
/// only from emitted rows. Adjacent rows meet at half pitch; spreading
/// farther would also erase a solid crossing a gap where a row was skipped.
fn row_cells(grid: &SkinGrid, mask: &[u64], rows: &[Line], pitch: f64) -> Vec<u64> {
    let g = grid.grid;
    let mut owned = vec![0; mask.len()];
    let mut front = Vec::new();
    let mut claim = |id: usize, next: &mut Vec<usize>| {
        let bit = 1 << (id % 64);
        let word = id / 64;
        if mask[word] & bit != 0 && owned[word] & bit == 0 {
            owned[word] |= bit;
            next.push(id);
        }
    };
    for row in rows {
        walk(grid, row.pts[0], row.pts[1], |_, _, id| {
            if let Some(id) = id {
                claim(id, &mut front);
            }
        });
    }
    let mut next = Vec::new();
    for _ in 0..(0.5 * pitch / g.h).ceil() as usize {
        if front.is_empty() {
            break;
        }
        for id in front.drain(..) {
            if id % g.nx > 0 {
                claim(id - 1, &mut next);
            }
            if id % g.nx + 1 < g.nx {
                claim(id + 1, &mut next);
            }
            if id >= g.nx {
                claim(id - g.nx, &mut next);
            }
            if id + g.nx < g.len() {
                claim(id + g.nx, &mut next);
            }
        }
        std::mem::swap(&mut front, &mut next);
    }
    owned
}

/// Solid families have constant width. Preserve the original vertices between
/// cuts, including the seam of both explicitly and implicitly closed paths.
fn keep_unbridged(line: Line, grid: &SkinGrid, owned: &[u64], out: &mut Vec<Line>) {
    let n = line.pts.len();
    let looped = line.closed || line.pts.first() == line.pts.last();
    let mut runs = Vec::new();
    let mut run = Vec::new();
    let mut cut = false;
    for i in 0..n - 1 + usize::from(line.closed) {
        let (a, b) = (line.pts[i], line.pts[(i + 1) % n]);
        let mut start = 0.0;
        walk(grid, a, b, |lo, hi, id| {
            if id.is_some_and(|id| owned[id / 64] & (1 << (id % 64)) != 0) {
                cut = true;
                if lo > start {
                    if run.is_empty() {
                        run.push(a + (b - a) * start);
                    }
                    run.push(a + (b - a) * lo);
                }
                if !run.is_empty() {
                    runs.push(std::mem::take(&mut run));
                }
                start = hi;
            }
        });
        if start < 1.0 {
            if run.is_empty() {
                run.push(a + (b - a) * start);
            }
            run.push(b);
        }
    }
    if !cut {
        out.push(line);
        return;
    }
    if !run.is_empty() {
        if looped
            && runs
                .first()
                .is_some_and(|first| first.first() == run.last())
        {
            run.extend_from_slice(&runs[0][1..]);
            runs[0] = run;
        } else {
            runs.push(run);
        }
    }
    let width = line.width[0];
    for pts in runs {
        let piece = Line {
            width: vec![width; pts.len()],
            pts,
            closed: false,
            ..line
        };
        if piece.length() >= 0.5 * width {
            out.push(piece);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{infill_layer, shell_line, straight, InfillParams, MaskCache, Region, WallParams};

    fn step(vertical: bool, density: f64) -> Vec<Line> {
        let point = |x, y| {
            if vertical {
                V2::new(y, x)
            } else {
                V2::new(x, y)
            }
        };
        let regions: Vec<_> = (0..30)
            .map(|i| {
                let y = if i < 14 { 181.0 } else { 176.95 };
                let mut ring = vec![
                    point(155.0, 169.0),
                    point(195.0, 169.0),
                    point(195.0, y),
                    point(155.0, y),
                ];
                if vertical {
                    ring.reverse();
                }
                Region::new(vec![ring])
            })
            .collect();
        let mut ip = InfillParams::new(0.4);
        ip.bridge.density = density;
        if vertical {
            ip.bridge.angle = Some(90.0);
        } else if density < 1.0 {
            ip.bridge.angle = Some(0.0);
        }
        let p = WallParams::new(0.4, 2);
        let cache = MaskCache::new(&regions, ip.skin_res, regions.len());
        infill_layer(&regions[14], &cache, 14, 3.0, &p, &ip, None)
    }

    fn crossings(lines: &[Line], x: f64, vertical: bool) -> Vec<(f64, Kind)> {
        let point = |p: V2| if vertical { V2::new(p.y, p.x) } else { p };
        let mut rows = Vec::new();
        for line in lines {
            if !matches!(
                line.kind,
                Kind::Solid | Kind::TopSolid | Kind::InternalBridge
            ) {
                continue;
            }
            for pair in line.pts.windows(2) {
                let a = point(pair[0]);
                let b = point(pair[1]);
                if a.x.min(b.x) <= x && x < a.x.max(b.x) {
                    rows.push((a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x), line.kind));
                }
            }
        }
        rows
    }

    #[test]
    fn a_stepped_shell_and_internal_bridge_do_not_share_a_lane() {
        for vertical in [false, true] {
            let lines = step(vertical, 1.05);
            for x in [160.0, 175.0, 190.0] {
                let rows = crossings(&lines, x, vertical);
                for y in [
                    169.91, 170.31, 170.71, 171.05, 174.86, 175.24, 175.63, 176.02,
                ] {
                    let expected = if y < 171.0 {
                        Kind::Solid
                    } else {
                        Kind::InternalBridge
                    };
                    let hits: Vec<_> = rows
                        .iter()
                        .filter(|(v, _)| (v - y).abs() < 0.15)
                        .map(|r| r.1)
                        .collect();
                    assert_eq!(
                        hits,
                        [expected],
                        "vertical={vertical}, at {x}, {y}: {rows:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_bridge_pitch_missing_the_entire_step_leaves_the_shell_intact() {
        let lines = step(false, 0.001);
        let rows = crossings(&lines, 175.0, false);
        assert_eq!(rows.len(), 8, "{rows:?}");
        assert!(rows.iter().all(|r| r.1 == Kind::Solid));
    }

    #[test]
    fn a_skipped_short_row_leaves_the_crossing_solid_in_the_gap() {
        let grid = SkinGrid {
            grid: hfw_walls::field::Grid {
                origin: V2::ZERO,
                h: 0.1,
                nx: 5,
                ny: 13,
            },
            words: 2,
        };
        let at = |y| V2::new(0.2, y);
        let rows = [0.2, 1.0]
            .map(|y| straight(V2::new(0.0, y), V2::new(0.4, y), 0.4, Kind::InternalBridge));
        let mut lines = vec![straight(at(0.0), at(1.2), 0.4, Kind::Solid)];
        replace_solids(&mut lines, &grid, &[u64::MAX; 2], &rows, 0.4);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].pts[0].dist(at(0.45)) < 1e-9);
        assert!(lines[0].pts[1].dist(at(0.75)) < 1e-9);
    }

    #[test]
    fn only_the_printed_span_opens_a_loop_in_either_direction() {
        let grid = SkinGrid {
            grid: hfw_walls::field::Grid {
                origin: V2::ZERO,
                h: 1.0,
                nx: 10,
                ny: 6,
            },
            words: 1,
        };
        let at = |x| V2::new(x, 1.0);
        let mask = [(1 << 12) | (1 << 14) | (1 << 15) | (1 << 16)];
        let row = straight(at(3.5), at(6.5), 1.0, Kind::InternalBridge);
        for reverse in [false, true] {
            for closed in [false, true] {
                let mut corners = vec![at(1.0), at(8.0), V2::new(8.0, 4.0), V2::new(1.0, 4.0)];
                if reverse {
                    corners.reverse();
                }
                if !closed {
                    corners.push(corners[0]);
                }
                let mut solid = shell_line(corners, 1.0, 1.2);
                solid.kind = Kind::TopSolid;
                solid.closed = closed;
                let mut lines = vec![solid];
                replace_solids(&mut lines, &grid, &mask, std::slice::from_ref(&row), 2.0);
                assert_eq!(lines.len(), 1);
                let piece = &lines[0];
                assert!(!piece.closed);
                assert_eq!(piece.kind, Kind::TopSolid);
                assert_eq!(piece.flow, 1.2);
                assert_eq!(piece.width, [1.0; 6]);
                assert!((piece.length() - 17.0).abs() < 1e-9);
                let mut expected = [at(6.5), at(3.5)];
                if reverse {
                    expected.reverse();
                }
                assert!(piece.pts[0].dist(expected[0]) < 1e-9);
                assert!(piece.pts[5].dist(expected[1]) < 1e-9);
            }
        }
    }
}
