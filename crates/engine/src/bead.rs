//! Nominal planar footprints shared by the fragment and support checks.

use hfw_kernel::{seg_closest, V2};
use hfw_walls::Line;

#[derive(Clone, Copy)]
pub(super) struct Bead {
    pub(super) a: V2,
    pub(super) b: V2,
    pub(super) radius: f64,
}

pub(super) fn beads(line: &Line) -> impl Iterator<Item = Bead> + '_ {
    let n = line.pts.len();
    let count = if line.closed { n } else { n.saturating_sub(1) };
    (0..count).map(move |i| {
        let j = (i + 1) % n;
        Bead {
            a: line.pts[i],
            b: line.pts[j],
            radius: 0.5 * line.width[i].max(line.width[j]),
        }
    })
}

impl Bead {
    fn straddles(self, other: Self) -> bool {
        let d = self.b - self.a;
        d.cross(other.a - self.a) * d.cross(other.b - self.a) < 0.0
    }

    pub(super) fn crosses(self, other: Self) -> bool {
        self.straddles(other) && other.straddles(self)
    }

    pub(super) fn reaches(self, p: V2, extra: f64) -> bool {
        seg_closest(p, self.a, self.b).0 <= self.radius + extra
    }

    pub(super) fn touches(self, other: Self) -> bool {
        let reach = self.radius + other.radius;
        if self.a.x.min(self.b.x) > other.a.x.max(other.b.x) + reach
            || other.a.x.min(other.b.x) > self.a.x.max(self.b.x) + reach
            || self.a.y.min(self.b.y) > other.a.y.max(other.b.y) + reach
            || other.a.y.min(other.b.y) > self.a.y.max(self.b.y) + reach
        {
            return false;
        }
        self.crosses(other)
            || self.reaches(other.a, other.radius)
            || self.reaches(other.b, other.radius)
            || other.reaches(self.a, self.radius)
            || other.reaches(self.b, self.radius)
    }
}
