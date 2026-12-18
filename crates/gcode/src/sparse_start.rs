//! Entry choice for an already ordered, single-segment sparse path.

use hfw_kernel::V2;

const EPS: f64 = 1e-9;

struct Bead {
    a: V2,
    b: V2,
    radius: f64,
}

/// Only the immediately underlying layer and material already laid on this one.
#[derive(Default)]
pub(crate) struct Footprints {
    below: Vec<Bead>,
    here: Vec<Bead>,
}

impl Footprints {
    pub(crate) fn begin_layer(&mut self, contiguous: bool) {
        std::mem::swap(&mut self.below, &mut self.here);
        self.here.clear();
        if !contiguous {
            self.below.clear();
        }
    }

    pub(crate) fn add(&mut self, a: V2, b: V2, width: f64) {
        if width > 0.0 && a != b {
            self.here.push(Bead {
                a,
                b,
                radius: width * 0.5,
            });
        }
    }

    /// Compare travel along the stroke to first bead contact from each end.
    /// A supported start is already optimal; no contact and equal leads are ties.
    pub(crate) fn prefer_end(&self, start: V2, end: V2, width: f64) -> bool {
        let length = start.dist(end);
        if length < 1e-4 || width <= 0.0 {
            return false;
        }
        let axis = (end - start).norm();
        let mut first = f64::INFINITY;
        let mut last = f64::NEG_INFINITY;
        for bead in self.here.iter().chain(&self.below) {
            let reach = bead.radius + width * 0.5;
            if bead.a.x.min(bead.b.x) > start.x.max(end.x) + reach + EPS
                || bead.a.x.max(bead.b.x) < start.x.min(end.x) - reach - EPS
                || bead.a.y.min(bead.b.y) > start.y.max(end.y) + reach + EPS
                || bead.a.y.max(bead.b.y) < start.y.min(end.y) - reach - EPS
            {
                continue;
            }
            let project = |p: V2| V2::new(axis.dot(p - start), axis.cross(p - start));
            let (lo, hi) = contact(project(bead.a), project(bead.b), reach);
            if hi < -EPS || lo > length + EPS {
                continue;
            }
            first = first.min(lo);
            if first <= EPS {
                return false;
            }
            last = last.max(hi);
        }
        (length - last).max(0.0) + EPS < first
    }
}

/// Intersection of the stroke's infinite X axis with a round-ended bead
/// expanded by the stroke radius. Extrema lie on the end discs or straight
/// flanks. Parallel flanks need no special intersection: the discs span them.
fn contact(a: V2, b: V2, radius: f64) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in [a, b] {
        if p.y.abs() <= radius + EPS {
            let half = (radius * radius - p.y * p.y).max(0.0).sqrt();
            lo = lo.min(p.x - half);
            hi = hi.max(p.x + half);
        }
    }
    let d = b - a;
    if d.y != 0.0 {
        let offset = d.norm().perp() * radius;
        for p in [a + offset, a - offset] {
            let t = -p.y / d.y;
            if (0.0..=1.0).contains(&t) {
                let x = p.x + t * d.x;
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_both_widths_and_keeps_ties_including_no_contact() {
        let mut footprints = Footprints::default();
        let flip = |f: &Footprints| f.prefer_end(V2::ZERO, V2::new(10., 0.), 0.4);
        assert!(!flip(&footprints));
        footprints.add(V2::new(10.5, -2.), V2::new(10.5, 2.), 0.4);
        assert!(!flip(&footprints));
        footprints.add(V2::new(10.5, -2.), V2::new(10.5, 2.), 0.6);
        assert!(flip(&footprints));
        footprints.begin_layer(true);
        footprints.add(V2::new(-1., 0.4), V2::new(0., 0.4), 0.4);
        assert!(!flip(&footprints));
        footprints.begin_layer(true);
        assert!(!flip(&footprints));
    }

    #[test]
    fn clear_ends_compare_first_contact_along_the_stroke_not_nearest_material() {
        let mut footprints = Footprints::default();
        let flip = |f: &Footprints| f.prefer_end(V2::ZERO, V2::new(0., 10.), 0.4);
        footprints.add(V2::new(-2., 8.), V2::new(2., 8.), 0.4);
        footprints.add(V2::new(0.41, 0.), V2::new(0.41, 1.), 0.4);
        assert!(flip(&footprints));
        footprints.add(V2::new(0., 2.), V2::new(0., 3.), 0.4);
        assert!(!flip(&footprints));
        footprints.add(V2::new(0.3, 8.5), V2::new(1., 9.), 0.4);
        assert!(flip(&footprints));
    }

    #[test]
    fn oblique_sides_and_round_caps_bound_the_contact_interval() {
        let (lo, hi) = contact(V2::new(1., -2.), V2::new(5., 2.), 0.5);
        assert!((lo - (3. - 0.5_f64.sqrt())).abs() < EPS);
        assert!((hi - (3. + 0.5_f64.sqrt())).abs() < EPS);
        let (lo, hi) = contact(V2::new(2., 0.3), V2::new(5., 0.3), 0.5);
        assert!((lo - 1.6).abs() < EPS && (hi - 5.4).abs() < EPS);
    }
}
