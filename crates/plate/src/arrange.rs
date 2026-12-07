//! Packing several objects onto one bed.
//!
//! Laying objects out in a row is what a person does by hand, and it wastes the
//! bed as soon as the parts are not all the same height: a tall part and two
//! short ones fit in the space one row of talls leaves empty. This is a shelf-free
//! packer — MaxRects with a best-short-side-fit score — which keeps the free space
//! as a list of rectangles, places each object in the gap it wastes least, and
//! splits the rectangles it lands in.
//!
//! Everything is packed at a footprint of the object's own bounding box plus half
//! the spacing on each side, so a spacing of 5 mm leaves 5 mm of air between any
//! two objects and 2.5 mm at the bed edge. Each object may be turned a quarter
//! turn, because a part that is 200 mm long and 30 mm wide across is a different
//! problem on a 250 mm bed than on a 350 mm one.

use hfw_engine::MeshTransform;

/// One object as the arranger sees it: where its box is now, and whether a file
/// put it there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    /// Lowest and highest X and Y of the object, in millimetres.
    pub bounds: (f64, f64, f64, f64),
    /// True when the file placed this object, so its coordinates are kept.
    pub positioned: bool,
}

/// The transform that puts an object whose bounds are `bounds` where `placement`
/// says, turning it a quarter turn when the packer did.
pub fn transform_for(bounds: (f64, f64, f64, f64), placement: Placement) -> MeshTransform {
    let (min_x, min_y, max_x, max_y) = bounds;
    if placement.angle_degrees == 0.0 {
        return MeshTransform {
            translation_mm: [placement.x - min_x, placement.y - min_y, 0.0],
            ..MeshTransform::default()
        };
    }
    let (centre_x, centre_y) = (0.5 * (min_x + max_x), 0.5 * (min_y + max_y));
    let (extent_x, extent_y) = turned_extent(max_x - min_x, max_y - min_y, placement.angle_degrees);
    MeshTransform {
        rotation_degrees: [0.0, 0.0, placement.angle_degrees],
        // The placement names the corner of the turned footprint and the turn is about
        // the object's own centre, so the translation carries that centre to the middle
        // of the footprint it was given.
        translation_mm: [
            placement.x + 0.5 * extent_x - centre_x,
            placement.y + 0.5 * extent_y - centre_y,
            0.0,
        ],
        ..MeshTransform::default()
    }
}

/// The box an object's own box covers once turned by an angle about its centre.
///
/// A diagonal turn is bounded by the box's diagonal in both directions - (w + h) /
/// sqrt(2) - which is conservative for a shape that is not a rectangle and so never
/// lets two parts overlap, at the price of some wasted bed.
fn turned_extent(width: f64, height: f64, angle: f64) -> (f64, f64) {
    let turns = angle / 90.0;
    if (turns - turns.round()).abs() < 1e-9 {
        // A whole number of quarter turns swaps the extents when it is odd.
        return if (turns.round() as i64).rem_euclid(2) == 1 {
            (height, width)
        } else {
            (width, height)
        };
    }
    let diagonal = (width + height) / std::f64::consts::SQRT_2;
    (diagonal, diagonal)
}

/// Where every object goes: one transform per footprint, in the order given.
///
/// Objects a file positioned keep their coordinates, and the rest are laid out to
/// their right, wrapping as the bed runs out. When nothing was positioned the
/// packer takes the whole bed instead, turning a part a quarter turn where that is
/// what makes it fit. The two rules are here together because they are one
/// decision: a plate with a file's layout keeps it.
pub fn layout(
    items: &[Footprint],
    bed: (f64, f64),
    spacing: f64,
) -> Result<Vec<MeshTransform>, TooLarge> {
    if !items.iter().any(|item| item.positioned) {
        let boxes: Vec<Item> = items
            .iter()
            .map(|item| Item {
                width: item.bounds.2 - item.bounds.0,
                height: item.bounds.3 - item.bounds.1,
            })
            .collect();
        let placements = pack(&boxes, bed, spacing)?;
        return Ok(items
            .iter()
            .zip(placements)
            .map(|(item, placement)| transform_for(item.bounds, placement))
            .collect());
    }

    let row_start = items
        .iter()
        .filter(|item| item.positioned)
        .map(|item| item.bounds.2)
        .fold(None::<f64>, |worst, right| {
            Some(worst.map_or(right, |worst: f64| worst.max(right)))
        })
        .map_or(0.0, |right| right + spacing);
    let row_y = items
        .iter()
        .filter(|item| item.positioned)
        .map(|item| item.bounds.1)
        .fold(None::<f64>, |best, low| {
            Some(best.map_or(low, |best: f64| best.min(low)))
        })
        .unwrap_or(0.0);

    let mut transforms = Vec::with_capacity(items.len());
    let mut cursor_x = row_start;
    let mut cursor_y = row_y;
    let mut row_height: f64 = 0.0;
    for (index, item) in items.iter().enumerate() {
        if item.positioned {
            transforms.push(MeshTransform::default());
            continue;
        }
        let (min_x, min_y, max_x, max_y) = item.bounds;
        let (width, height) = (max_x - min_x, max_y - min_y);
        if cursor_x > row_start && cursor_x + width > bed.0 {
            cursor_x = row_start;
            cursor_y += row_height + spacing;
            row_height = 0.0;
        }
        if cursor_x + width > bed.0 || cursor_y + height > bed.1 {
            return Err(TooLarge {
                item: index,
                footprint: (width, height),
                bed,
            });
        }
        transforms.push(MeshTransform {
            translation_mm: [cursor_x - min_x, cursor_y - min_y, 0.0],
            ..MeshTransform::default()
        });
        cursor_x += width + spacing;
        row_height = row_height.max(height);
    }
    Ok(transforms)
}

/// Footprint of one object, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    /// Extent along X before any rotation.
    pub width: f64,
    /// Extent along Y before any rotation.
    pub height: f64,
}

/// Where one object goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Lowest X of the object's box on the bed, in millimetres.
    pub x: f64,
    /// Lowest Y of the object's box on the bed, in millimetres.
    pub y: f64,
    /// True when the object was turned a quarter turn, so its footprint is
    /// `height` by `width`.
    pub rotated: bool,
    /// Degrees the object is turned about its own box centre: 0, 90, 45 or 135.
    ///
    /// A quarter turn is a footprint a person expects and a surface finish they
    /// chose; a diagonal turn is the last resort that keeps a part on the bed at
    /// all, and the packer only reaches for it when neither upright nor turned
    /// fits.
    pub angle_degrees: f64,
}

/// An object that does not fit, and the bed it does not fit on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooLarge {
    /// Index of the object in the input, upright or turned.
    pub item: usize,
    /// Footprint the packer could offer it.
    pub footprint: (f64, f64),
    /// Bed the packer worked in.
    pub bed: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn top(&self) -> f64 {
        self.y + self.height
    }

    fn contains(&self, other: &Rect) -> bool {
        other.x >= self.x - 1e-9
            && other.y >= self.y - 1e-9
            && other.right() <= self.right() + 1e-9
            && other.top() <= self.top() + 1e-9
    }

    fn intersects(&self, other: &Rect) -> bool {
        other.x < self.right() - 1e-9
            && other.right() > self.x + 1e-9
            && other.y < self.top() - 1e-9
            && other.top() > self.y + 1e-9
    }
}

/// Packs every item onto a bed, or reports the first one that cannot fit.
///
/// The result is centred on the bed: the packer works from the origin, and a plate
/// that hugs one corner looks like a mistake even when every part fits.
pub fn pack(items: &[Item], bed: (f64, f64), spacing: f64) -> Result<Vec<Placement>, TooLarge> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|left, right| {
        let area = |index: usize| items[index].width * items[index].height;
        let longest = |index: usize| items[index].width.max(items[index].height);
        longest(*right)
            .partial_cmp(&longest(*left))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                area(*right)
                    .partial_cmp(&area(*left))
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(left.cmp(right))
    });

    let mut free = vec![Rect {
        x: 0.0,
        y: 0.0,
        width: bed.0,
        height: bed.1,
    }];
    let mut placed: Vec<Option<Placement>> = vec![None; items.len()];
    for index in order {
        let item = items[index];
        let padded = (item.width + spacing, item.height + spacing);
        // Preference order, and it is a preference rather than a search: upright first,
        // then a quarter turn, and only then the two diagonals. A diagonal turn changes
        // the surface finish a person asked for, so it is offered when it is the only
        // way the part fits at all - which is what a long part on a narrow bed is.
        let diagonal = (padded.0 + padded.1) / std::f64::consts::SQRT_2;
        let footprint = vec![
            (padded.0, padded.1, false, 0.0),
            (padded.1, padded.0, true, 90.0),
            (diagonal, diagonal, true, 45.0),
            (diagonal, diagonal, true, 135.0),
        ];
        let mut best: Option<(f64, f64, Placement)> = None;
        for (width, height, rotated, angle) in footprint {
            // The angle is a preference, not a score: the first orientation that fits
            // anywhere wins, and the fit score only chooses between the places that one
            // orientation can go. Scored together, a diagonal turn wins on a square bed
            // for an object that would have gone upright - which is how a cube came out
            // turned 45 degrees.
            let mut best_here: Option<(f64, f64, Placement)> = None;
            for rect in &free {
                if width > rect.width + 1e-9 || height > rect.height + 1e-9 {
                    continue;
                }
                let leftover_width = rect.width - width;
                let leftover_height = rect.height - height;
                let short = leftover_width.min(leftover_height);
                let long = leftover_width.max(leftover_height);
                let candidate = Placement {
                    x: rect.x + 0.5 * spacing,
                    y: rect.y + 0.5 * spacing,
                    rotated,
                    angle_degrees: angle,
                };
                let better = match best_here {
                    None => true,
                    Some((best_short, best_long, _)) => {
                        short < best_short - 1e-9
                            || ((short - best_short).abs() <= 1e-9 && long < best_long - 1e-9)
                    }
                };
                if better {
                    best_here = Some((short, long, candidate));
                }
            }
            if let Some((short, long, candidate)) = best_here {
                best = Some((short, long, candidate));
                break;
            }
        }
        let Some((_, _, placement)) = best else {
            return Err(TooLarge {
                item: index,
                footprint: (item.width + spacing, item.height + spacing),
                bed,
            });
        };
        let (placed_width, placed_height) = match placement.angle_degrees as i64 {
            0 => (padded.0, padded.1),
            90 => (padded.1, padded.0),
            _ => (diagonal, diagonal),
        };
        let used = Rect {
            x: placement.x - 0.5 * spacing,
            y: placement.y - 0.5 * spacing,
            width: placed_width,
            height: placed_height,
        };
        free = split(free, &used);
        placed[index] = Some(placement);
    }

    let mut placements: Vec<Placement> =
        placed.into_iter().map(|p| p.expect("all placed")).collect();
    centre(&mut placements, items, bed);
    Ok(placements)
}

/// Shifts the arrangement so its own centre sits at the centre of the bed.
fn centre(placements: &mut [Placement], items: &[Item], bed: (f64, f64)) {
    let mut low = (f64::INFINITY, f64::INFINITY);
    let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (index, placement) in placements.iter().enumerate() {
        let (width, height) = footprint(items[index], *placement);
        low = (low.0.min(placement.x), low.1.min(placement.y));
        high = (
            high.0.max(placement.x + width),
            high.1.max(placement.y + height),
        );
    }
    if !low.0.is_finite() {
        return;
    }
    let shift_x = 0.5 * (bed.0 - (high.0 - low.0)) - low.0;
    let shift_y = 0.5 * (bed.1 - (high.1 - low.1)) - low.1;
    for placement in placements.iter_mut() {
        placement.x = (placement.x + shift_x).max(0.0);
        placement.y = (placement.y + shift_y).max(0.0);
    }
}

/// The footprint an object occupies once placed.
pub fn footprint(item: Item, placement: Placement) -> (f64, f64) {
    turned_extent(item.width, item.height, placement.angle_degrees)
}

/// Splits free rectangles around a rect that has just been used, and drops the
/// pieces wholly covered by another.
fn split(free: Vec<Rect>, used: &Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::with_capacity(free.len() + 4);
    for rect in free {
        if !rect.intersects(used) {
            out.push(rect);
            continue;
        }
        if used.x > rect.x + 1e-9 {
            out.push(Rect {
                x: rect.x,
                y: rect.y,
                width: used.x - rect.x,
                height: rect.height,
            });
        }
        if used.right() < rect.right() - 1e-9 {
            out.push(Rect {
                x: used.right(),
                y: rect.y,
                width: rect.right() - used.right(),
                height: rect.height,
            });
        }
        if used.y > rect.y + 1e-9 {
            out.push(Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: used.y - rect.y,
            });
        }
        if used.top() < rect.top() - 1e-9 {
            out.push(Rect {
                x: rect.x,
                y: used.top(),
                width: rect.width,
                height: rect.top() - used.top(),
            });
        }
    }
    let mut pruned: Vec<Rect> = Vec::with_capacity(out.len());
    for (index, rect) in out.iter().enumerate() {
        let covered = out
            .iter()
            .enumerate()
            .any(|(other, candidate)| other != index && candidate.contains(rect));
        if !covered {
            pruned.push(*rect);
        }
    }
    pruned
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part too long for the bed in either axis still fits turned diagonally.
    ///
    /// This is the case the arranger used to refuse: quarter turns alone leave a 200 x 30
    /// part 200 mm long, and a 170 mm bed takes it only on the diagonal, where its footprint
    /// is (200 + 30) / sqrt(2) = 162.6 mm. The diagonal is offered last, so a part that fits
    /// upright is never turned for it - and a turn changes the surface finish, which is the
    /// owner's to choose, not the packer's.
    #[test]
    fn a_part_that_only_fits_turned_diagonally_is_placed() {
        let long = Item {
            width: 200.0,
            height: 30.0,
        };
        let bed = (170.0, 170.0);
        let placements = pack(&[long], bed, 0.0).expect("a diagonal turn makes it fit");
        let placement = placements[0];
        assert!(
            placement.angle_degrees.abs() > 44.0 && placement.angle_degrees.abs() < 46.0
                || (placement.angle_degrees - 135.0).abs() < 1.0,
            "expected a diagonal turn, got {}",
            placement.angle_degrees
        );
        let (width, height) = footprint(long, placement);
        assert!(
            width <= bed.0 + 1e-9 && height <= bed.1 + 1e-9,
            "{width} x {height} on a 170 bed"
        );
        // And on a bed that takes it upright, it stays upright.
        let wide = pack(&[long], (220.0, 220.0), 0.0).expect("it fits upright");
        assert_eq!(
            wide[0].angle_degrees, 0.0,
            "a part that fits upright must not be turned"
        );
    }

    const CUBE: Item = Item {
        width: 20.0,
        height: 20.0,
    };

    fn inside(placements: &[Placement], items: &[Item], bed: (f64, f64)) -> bool {
        placements.iter().enumerate().all(|(index, placement)| {
            let (width, height) = footprint(items[index], *placement);
            placement.x >= -1e-9
                && placement.y >= -1e-9
                && placement.x + width <= bed.0 + 1e-9
                && placement.y + height <= bed.1 + 1e-9
        })
    }

    fn separated(placements: &[Placement], items: &[Item], spacing: f64) -> bool {
        for (index, left) in placements.iter().enumerate() {
            let (left_w, left_h) = footprint(items[index], *left);
            for (other, right) in placements.iter().enumerate().skip(index + 1) {
                let (right_w, right_h) = footprint(items[other], *right);
                let gap_x = (right.x - (left.x + left_w)).max(left.x - (right.x + right_w));
                let gap_y = (right.y - (left.y + left_h)).max(left.y - (right.y + right_h));
                if gap_x < spacing - 1e-6 && gap_y < spacing - 1e-6 {
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn one_object_is_centred_on_the_bed() {
        let placements = pack(&[CUBE], (220.0, 220.0), 5.0).expect("fits");
        assert!((placements[0].x - 100.0).abs() < 1e-9, "{placements:?}");
        assert!((placements[0].y - 100.0).abs() < 1e-9, "{placements:?}");
    }

    #[test]
    fn four_objects_fit_without_touching_and_stay_inside_the_bed() {
        let items = [CUBE; 4];
        let placements = pack(&items, (220.0, 220.0), 5.0).expect("fits");
        assert!(
            inside(&placements, &items, (220.0, 220.0)),
            "{placements:?}"
        );
        assert!(separated(&placements, &items, 5.0), "{placements:?}");
    }

    #[test]
    fn an_object_longer_than_the_bed_is_turned_a_quarter_turn() {
        let item = Item {
            width: 50.0,
            height: 25.0,
        };
        let placements = pack(&[item], (30.0, 60.0), 0.0).expect("fits turned");
        assert!(placements[0].rotated, "{placements:?}");
        let (width, height) = footprint(item, placements[0]);
        assert!((width - 25.0).abs() < 1e-9 && (height - 50.0).abs() < 1e-9);
    }

    #[test]
    fn an_object_that_cannot_fit_at_all_is_reported_with_its_size() {
        let item = Item {
            width: 300.0,
            height: 10.0,
        };
        let error = pack(&[item], (220.0, 220.0), 5.0).expect_err("too wide");
        assert_eq!(error.item, 0);
        assert!((error.bed.0 - 220.0).abs() < 1e-9);
    }

    #[test]
    fn the_packer_uses_the_second_row_rather_than_one_long_row() {
        let items = [CUBE; 6];
        let placements = pack(&items, (100.0, 220.0), 5.0).expect("fits");
        assert!(
            inside(&placements, &items, (100.0, 220.0)),
            "{placements:?}"
        );
        assert!(separated(&placements, &items, 5.0), "{placements:?}");
        let rows = placements
            .iter()
            .map(|placement| (placement.y * 100.0).round() as i64)
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            rows.len() >= 2,
            "six 20 mm cubes do not fit on one 100 mm row"
        );
    }

    #[test]
    fn packing_is_deterministic() {
        let items = [CUBE; 5];
        let first = pack(&items, (220.0, 220.0), 5.0).expect("fits");
        let second = pack(&items, (220.0, 220.0), 5.0).expect("fits");
        assert_eq!(first, second);
    }
}
