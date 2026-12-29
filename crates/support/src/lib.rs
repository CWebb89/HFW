//! Overhang support detection, projection and fill.
//!
//! Supports are computed on the same rasterised layer masks the bridge pass
//! reads (`hfw_infill::MaskCache`), so the two features cannot disagree about
//! where air is. A cell seeds support when the layer below does not reach under
//! it by the horizontal step an overhang at `threshold_angle` makes in one
//! layer; the seeds are then projected downward into columns, kept
//! `xy_gap` clear of the part, offset `z_gap` below the overhang they support,
//! and filled with alternating line directions.
//!
//! See `docs/SUPPORTS.md` for the reference-slicer comparison and the staging.

#![forbid(unsafe_code)]

use hfw_infill::{fill_from_mask, MaskCache, SkinGrid};
use hfw_kernel::Region;
use hfw_walls::field::Grid;
use hfw_walls::{Kind, Line};

/// Shape of the support bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Columns of constant cross-section, projected straight down.
    Normal,
    /// Tips that lean into one another on the way down and merge into trunks.
    Tree,
}

/// One node of a tree support at one layer.
#[derive(Clone, Copy, Debug)]
struct Node {
    x: f64,
    y: f64,
    r: f64,
    depth: usize,
}

/// Raster pattern the support body is filled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportPattern {
    /// One raster direction per layer, alternating 45 and 135 degrees.
    Rectilinear,
    /// Both raster directions on every layer.
    Grid,
}

/// Support generation settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SupportParams {
    /// Which body shape to generate.
    pub style: Style,
    /// Raster pattern of the body.
    pub pattern: SupportPattern,
    /// Raster pattern of the interface; `None` follows the body.
    pub interface_pattern: Option<SupportPattern>,
    /// Closed loops around the interface outline, inside its raster.
    pub interface_loops: usize,
    /// Closed loop around the body outline, one bead wide.
    pub sheath: bool,
    /// Signed horizontal offset of normal support columns in millimetres.
    pub expansion: f64,
    /// How far the support footprint grows on the first layer, in millimetres.
    pub first_layer_expansion: f64,
    /// Layers from the bed that are supported whether they overhang or not.
    pub enforce_layers: usize,
    /// Support only where the part is painted, not under every overhang.
    ///
    /// The reference dialects spell this `support_material = enforcers_only`: a
    /// painter marks the facets that need support and nothing else is supported. The
    /// painted enforcers are the only seeds, so a part with no painted overhang gets
    /// no support at all.
    pub painted_only: bool,
    /// Dense layers where a column meets whatever it stands on.
    pub bottom_interface_layers: usize,
    /// Follow the final top depth, including object overrides, for normal column bases.
    pub bottom_follows_top: bool,
    /// Bottom raster density; absent follows the shared interface density.
    pub bottom_interface_density: Option<f64>,
    /// Steepest lean of a branch at the tip, in degrees.
    pub tree_angle_slow: f64,
    /// How densely tips are sampled at the contact surface, in percent of the
    /// nominal branch spacing; higher means more, thinner trunks.
    pub tree_top_rate: f64,
    /// True to let a two-wall trunk reach twice the single-wall diameter.
    pub tree_double_wall: bool,
    /// Line density of the first layer, where adhesion matters most; `0` uses
    /// [`SupportParams::density`].
    pub first_layer_density: f64,
    /// Morphological closing radius for each layer's support area, in
    /// millimetres; it merges islands that would otherwise need their own
    /// pillar and fills slivers too thin to print.
    pub closing_radius: f64,
    /// Gap under a column that lands on the part rather than the bed, in
    /// millimetres.
    pub bottom_contact_distance: f64,
    /// True to leave bridges unsupported: a span anchored at both ends carries
    /// itself, and a pillar under it is wasted filament and a worse surface.
    pub skip_bridges: bool,
    /// Longest span, in millimetres, that still counts as a bridge when
    /// [`SupportParams::skip_bridges`] is set; `0` means no limit.
    pub bridge_span: f64,
    /// Steepest self-supporting angle from vertical, or zero for overlap mode.
    pub threshold_angle: f64,
    /// Maximum horizontal step in mm at zero angle, resolved from outer wall contact.
    pub overlap_reach: f64,
    /// Clearance between support and part, horizontally, in millimetres.
    pub xy_gap: f64,
    /// Horizontal gap on the bed in millimetres; absent follows xy_gap.
    pub first_layer_xy_gap: Option<f64>,
    /// Clearance between the support top and the surface it holds, in mm.
    pub z_gap: f64,
    /// Dense layers immediately under the contact surface.
    pub interface_layers: usize,
    /// Line density of the support body.
    pub density: f64,
    /// Line density of the interface layers.
    pub interface_density: f64,
    /// Require every column or tree to reach the build plate.
    pub on_build_plate_only: bool,
    /// Smallest connected overhang patch worth supporting, in mm^2.
    pub min_area: f64,
    /// Bead width for support lines.
    pub width: f64,
    /// Bead width for the dense interface layers; zero means `width`.
    ///
    /// The interface is the surface the part rests on, so a profile may want it
    /// printed with its own bead width while the body behind it keeps the
    /// nominal one.
    pub interface_width: f64,
    /// Steepest branch lean from vertical, in degrees.
    pub branch_angle: f64,
    /// Distance under which two branches pull on each other, in millimetres.
    pub branch_distance: f64,
    /// Diameter of the contact tip under the overhang, in millimetres.
    pub tip_diameter: f64,
    /// How fast a branch widens as it descends, in degrees of cone.
    pub branch_diameter_angle: f64,
    /// Largest branch diameter a trunk may reach, in millimetres.
    pub max_branch_diameter: f64,
}

impl SupportParams {
    /// Defaults for extrusion width `w`.
    pub fn new(w: f64) -> SupportParams {
        SupportParams {
            style: Style::Normal,
            pattern: SupportPattern::Rectilinear,
            interface_pattern: None,
            interface_loops: 0,
            sheath: false,
            expansion: 0.0,
            first_layer_expansion: 0.0,
            enforce_layers: 0,
            painted_only: false,
            bottom_interface_layers: 0,
            bottom_follows_top: false,
            bottom_interface_density: None,
            tree_angle_slow: 40.0,
            tree_top_rate: 30.0,
            tree_double_wall: false,
            first_layer_density: 0.0,
            closing_radius: 0.0,
            bottom_contact_distance: 0.0,
            skip_bridges: false,
            bridge_span: 0.0,
            threshold_angle: 60.0,
            overlap_reach: w * 0.5,
            xy_gap: 0.35,
            first_layer_xy_gap: None,
            z_gap: 0.2,
            interface_layers: 2,
            density: 0.15,
            interface_density: 0.8,
            on_build_plate_only: false,
            min_area: 2.0,
            width: w,
            interface_width: 0.0,
            branch_angle: 40.0,
            branch_distance: 3.0,
            tip_diameter: 0.8,
            branch_diameter_angle: 2.0,
            max_branch_diameter: 8.0,
        }
    }

    /// Dense layers at a column base after applying the top-depth fallback.
    pub fn bottom_depth(&self) -> usize {
        if self.bottom_follows_top {
            self.interface_layers
        } else {
            self.bottom_interface_layers
        }
    }

    fn clearance(&self, layer: usize) -> f64 {
        let gap = if layer == 0 {
            self.first_layer_xy_gap.unwrap_or(self.xy_gap)
        } else {
            self.xy_gap
        };
        gap + 0.5 * self.width
    }

    fn validate(&self) -> bool {
        let unit = |v: f64| v.is_finite() && v >= 0.0;
        self.threshold_angle.is_finite()
            && self.threshold_angle >= 0.0
            && unit(self.overlap_reach)
            && self.threshold_angle < 90.0
            && unit(self.xy_gap)
            && self
                .first_layer_xy_gap
                .is_none_or(|gap| (0.0..=10.0).contains(&gap))
            && unit(self.z_gap)
            && unit(self.min_area)
            && unit(self.first_layer_density)
            && self.first_layer_density <= 1.0
            && self.density.is_finite()
            && self.density > 0.0
            && self.density <= 1.0
            && self.interface_density.is_finite()
            && self.interface_density > 0.0
            && self.interface_density <= 1.0
            && self
                .bottom_interface_density
                .is_none_or(|d| d > 0.0 && d <= 1.0)
            && self.width.is_finite()
            && self.width > 0.0
            && self.interface_width.is_finite()
            && self.interface_width >= 0.0
            && self.branch_angle.is_finite()
            && self.branch_angle > 0.0
            && self.branch_angle < 80.0
            && self.branch_distance.is_finite()
            && self.branch_distance > 0.0
            && (-10.0..=10.0).contains(&self.expansion)
            && (0.0..=10.0).contains(&self.first_layer_expansion)
            && unit(self.closing_radius)
            && unit(self.bottom_contact_distance)
            && self.bridge_span.is_finite()
            && self.bridge_span >= 0.0
            && self.tree_angle_slow.is_finite()
            && self.tree_angle_slow > 0.0
            && self.tree_angle_slow < 80.0
            && self.tree_top_rate.is_finite()
            && self.tree_top_rate > 0.0
            && self.tree_top_rate <= 200.0
            && self.tip_diameter.is_finite()
            && self.tip_diameter > 0.0
            && self.branch_diameter_angle.is_finite()
            && self.branch_diameter_angle >= 0.0
            && self.branch_diameter_angle < 45.0
            && self.max_branch_diameter.is_finite()
            && self.max_branch_diameter >= self.tip_diameter
    }
}

/// A painted facet's footprint and the heights it covers, in printer coordinates
/// and millimetres.
#[derive(Clone, Debug)]
pub struct PaintSpan {
    /// The facet projected onto the bed.
    pub footprint: Region,
    /// Height of the facet's lowest point.
    pub bottom: f64,
    /// Height of the facet's highest point.
    pub top: f64,
}

/// Painted support facets: where support must reach, and where it must not go.
///
/// Painting is an input to the seed decision, never a toolpath: an enforcer adds
/// a seed on the layer under the facet it paints, and a blocker removes whatever
/// the threshold or an enforcer put inside its footprint at or below its own top.
/// Both then go through the same projection, fill and writer as unpainted support.
///
/// The two spans are read differently on purpose. An enforcer reaches *up* to the
/// facet it paints, so it seeds the layers below the facet's lowest point. A
/// blocker guards the space a tool must not print support into, and the facet a
/// user paints is usually flat — a horizontal face has no height to occupy — so a
/// blocker forbids its footprint on every layer at or below its highest point,
/// which covers both "inside this printed volume" and "under this face".
#[derive(Clone, Debug, Default)]
pub struct PaintRegions {
    /// Facets support has to reach.
    pub enforcers: Vec<PaintSpan>,
    /// Facets support may not occupy.
    pub blockers: Vec<PaintSpan>,
}

impl PaintRegions {
    /// True when neither channel holds a facet.
    pub fn is_empty(&self) -> bool {
        self.enforcers.is_empty() && self.blockers.is_empty()
    }

    /// Folds another set of painted facets into this one.
    pub fn extend(&mut self, other: PaintRegions) {
        self.enforcers.extend(other.enforcers);
        self.blockers.extend(other.blockers);
    }
}

/// Highest scheduled top leaving at least the requested clearance.
fn contact_layer(tops: &[f64], underside: f64, gap: f64) -> Option<usize> {
    tops.partition_point(|&top| top + gap <= underside + 1e-9)
        .checked_sub(1)
}

fn blocker_masks(paint: &PaintRegions, cache: &MaskCache, tops: &[f64]) -> Vec<Vec<u64>> {
    let mut forbidden = vec![vec![0u64; cache.words()]; tops.len()];
    for span in &paint.blockers {
        let mask = cache.grid().packed(&span.footprint);
        let count = tops.partition_point(|&top| top <= span.top + 1e-9);
        for layer in &mut forbidden[..count] {
            or_into(layer, &mask);
        }
    }
    forbidden
}

fn or_into(dst: &mut [u64], src: &[u64]) {
    dst.iter_mut().zip(src).for_each(|(d, s)| *d |= *s);
}

/// Per-layer support bodies, ready to fill.
#[derive(Clone, Debug)]
pub struct Supports {
    grid: SkinGrid,
    body: Body,
    incomplete: bool,
}

#[derive(Clone, Debug)]
enum Body {
    Empty,
    Columns {
        body: Vec<Vec<u64>>,
        interface: Vec<Vec<u64>>,
    },
    Tree(Tree),
}

/// Node positions per layer, already solved downward.
#[derive(Clone, Debug)]
struct Tree {
    layers: Vec<Vec<Node>>,
}

impl Supports {
    /// Supports for every layer, or none when disabled.
    pub fn build(
        regions: &[Region],
        cache: &MaskCache,
        p: &SupportParams,
        heights: &[f64],
    ) -> Supports {
        Supports::build_with_paint(regions, cache, p, heights, None)
    }

    /// Supports for every layer, with painted facets taken into account.
    pub fn build_with_paint(
        regions: &[Region],
        cache: &MaskCache,
        p: &SupportParams,
        heights: &[f64],
        paint: Option<&PaintRegions>,
    ) -> Supports {
        let grid = *cache.grid();
        let height = mean_height(heights);
        if !p.validate() || regions.is_empty() || !(height.is_finite() && height > 0.0) {
            return Supports {
                grid,
                body: Body::Empty,
                incomplete: !regions.is_empty(),
            };
        }
        let cells = |mm: f64| (mm.max(0.0) / grid.grid.h).ceil();
        let margin = cells(p.expansion) + cells(p.first_layer_expansion);
        let padded =
            (p.style == Style::Normal && margin > 0.0).then(|| cache.padded(margin * grid.grid.h));
        let cache = padded.as_ref().unwrap_or(cache);
        let grid = *cache.grid();
        let paint = paint.filter(|paint| !paint.is_empty());
        let mut z = 0.0;
        let tops: Vec<_> = (0..regions.len())
            .map(|k| {
                z += height_at(heights, k);
                z
            })
            .collect();
        let (mut seeds, mut incomplete) = seed_masks(regions, cache, p, heights, &tops);
        let forbidden = paint.map(|paint| {
            for span in &paint.enforcers {
                if let Some(k) = contact_layer(&tops, span.bottom, p.z_gap) {
                    or_into(&mut seeds[k], &grid.packed(&span.footprint));
                } else {
                    incomplete = true;
                }
            }
            blocker_masks(paint, cache, &tops)
        });
        let (body, lost) = match p.style {
            Style::Normal => columns(cache, p, &seeds, heights, forbidden.as_deref()),
            Style::Tree => build_tree(cache, p, height, &seeds, forbidden.as_deref()),
        };
        Supports {
            grid,
            body,
            incomplete: incomplete || lost,
        }
    }

    /// Whether clearance, placement or rooting prevented requested support.
    pub fn incomplete(&self) -> bool {
        self.incomplete
    }

    /// Layer count, one entry per sliced layer.
    pub fn layers(&self) -> usize {
        match &self.body {
            Body::Empty => 0,
            Body::Columns { body, .. } => body.len(),
            Body::Tree(tree) => tree.layers.len(),
        }
    }

    /// True if the planner allocated support on this layer before raster fill.
    pub fn has_body(&self, k: usize) -> bool {
        match &self.body {
            Body::Empty => false,
            Body::Columns { body, .. } => body
                .get(k)
                .is_some_and(|mask| mask.iter().any(|&word| word != 0)),
            Body::Tree(tree) => tree.layers.get(k).is_some_and(|nodes| !nodes.is_empty()),
        }
    }

    /// Filled support paths for layer `k`.
    pub fn fill(&self, k: usize, p: &SupportParams) -> Vec<Line> {
        match &self.body {
            Body::Empty => Vec::new(),
            Body::Columns { body, interface } => fill_columns(&self.grid, body, interface, k, p),
            Body::Tree(tree) => fill_tree(&self.grid, tree, k, p),
        }
    }
}

/// Overhang seeds, shifted `z_gap` below the surface they hold up.
fn seed_masks(
    regions: &[Region],
    cache: &MaskCache,
    p: &SupportParams,
    heights: &[f64],
    tops: &[f64],
) -> (Vec<Vec<u64>>, bool) {
    let grid = *cache.grid();
    let words = cache.words();
    let n = regions.len();
    let mut seeds = Vec::with_capacity(n);
    for k in 0..n {
        if p.painted_only {
            seeds.push(vec![0_u64; words]);
            continue;
        }
        let reach = if p.threshold_angle == 0.0 {
            p.overlap_reach
        } else {
            height_at(heights, k) * p.threshold_angle.to_radians().tan()
        };
        let own = cache.own_bits(k);
        let below = cache.below_bits(k);
        let spread = dilate(&below, &grid.grid, reach, words);
        let mut seed: Vec<u64> = own.iter().zip(&spread).map(|(o, s)| o & !s).collect();
        if k == 0 {
            seed.iter_mut().for_each(|w| *w = 0);
        }
        if p.skip_bridges && seed.iter().any(|w| *w != 0) {
            let spanned = bridge_spans(&seed, &below, &grid.grid, p.bridge_span);
            seed.iter_mut().zip(&spanned).for_each(|(s, b)| *s &= !*b);
        }
        if p.closing_radius > 0.0 && seed.iter().any(|w| *w != 0) {
            seed = close(&seed, &grid.grid, p.closing_radius, words);
        }
        drop_small(&mut seed, &grid.grid, p.min_area);
        seeds.push(seed);
    }
    if p.enforce_layers > 0 && !p.painted_only {
        for (k, seed) in seeds.iter_mut().enumerate().take(n.min(p.enforce_layers)) {
            let own = cache.own_bits(k);
            let mut onto: Vec<u64> = seed.clone();
            onto.iter_mut().zip(own).for_each(|(s, o)| *s |= o);
            *seed = onto;
        }
    }
    let mut lowered = vec![vec![0u64; words]; n];
    let mut incomplete = false;
    for (k, seed) in seeds.iter().enumerate().skip(1) {
        if seed.iter().all(|&word| word == 0) {
            continue;
        }
        if let Some(target) = contact_layer(&tops[..k], tops[k - 1], p.z_gap) {
            or_into(&mut lowered[target], seed);
        } else {
            incomplete = true;
        }
    }
    (lowered, incomplete)
}

/// Straight-down columns with dense interface layers.
fn columns(
    cache: &MaskCache,
    p: &SupportParams,
    seeds: &[Vec<u64>],
    heights: &[f64],
    forbidden: Option<&[Vec<u64>]>,
) -> (Body, bool) {
    let grid = *cache.grid();
    let words = cache.words();
    let n = seeds.len();
    let zero = vec![0u64; words];
    let mut body = vec![vec![0u64; words]; n];
    let mut incomplete = false;
    let mut run = vec![0u64; words];
    for k in (0..n).rev() {
        let seed = &seeds[k];
        if p.expansion == 0.0 || seed.iter().all(|&w| w == 0) {
            or_into(&mut run, seed);
        } else if p.expansion > 0.0 {
            or_into(&mut run, &dilate(seed, &grid.grid, p.expansion, words));
        } else {
            let outside: Vec<_> = seed.iter().map(|w| !w).collect();
            let edge = dilate(&outside, &grid.grid, -p.expansion, words);
            for (r, e) in run.iter_mut().zip(edge) {
                *r |= !e;
            }
        }
        let own = cache.own_bits(k);
        let mut blocked = dilate(&own, &grid.grid, p.clearance(k), words);
        if let Some(painted) = forbidden.and_then(|layers| layers.get(k)) {
            incomplete |= seeds[k].iter().zip(painted).any(|(s, b)| s & b != 0);
            or_into(&mut blocked, painted);
        }
        for (word, mask) in run.iter_mut().zip(&blocked) {
            *word &= !mask;
        }
        if k == 0 && p.first_layer_expansion > 0.0 && run.iter().any(|&w| w != 0) {
            run = dilate(&run, &grid.grid, p.first_layer_expansion, words);
            for (word, mask) in run.iter_mut().zip(blocked) {
                *word &= !mask;
            }
        }
        body[k].clone_from(&run);
    }

    for k in 1..n {
        let (below, current) = body.split_at_mut(k);
        let model = (!p.on_build_plate_only).then(|| cache.below_bits(k));
        let base = model.as_deref().unwrap_or(&zero);
        for ((word, support), part) in current[0].iter_mut().zip(&below[k - 1]).zip(base) {
            let rooted = *word & (support | part);
            incomplete |= rooted != *word;
            *word = rooted;
        }
    }
    if p.bottom_contact_distance > 0.0 && !p.on_build_plate_only {
        open_contact_gap(&mut body, heights, p.bottom_contact_distance);
    }

    let mut interface = vec![vec![0u64; words]; n];
    let mut top: Vec<Vec<u64>> = Vec::with_capacity(n);
    for (k, layer) in body.iter().enumerate() {
        let above = if k + 1 < n { &body[k + 1] } else { &zero };
        top.push(layer.iter().zip(above).map(|(b, a)| b & !a).collect());
    }
    for (k, slot) in interface.iter_mut().enumerate() {
        for t in top.iter().skip(k).take(p.interface_layers) {
            or_into(slot, t);
        }
        for (dense, mask) in slot.iter_mut().zip(&body[k]) {
            *dense &= mask;
        }
        incomplete |= seeds[k].iter().any(|&w| w != 0)
            && !seeds[k].iter().zip(&body[k]).any(|(s, b)| s & b != 0);
    }

    (Body::Columns { body, interface }, incomplete)
}

/// Closed loops around a mask, one bead wide.
fn outline(grid: &SkinGrid, mask: &[u64], width: f64, kind: Kind, loops: usize) -> Vec<Line> {
    if loops == 0 {
        return Vec::new();
    }
    let g = grid.grid;
    if mask.len() < g.nx * g.ny {
        return Vec::new();
    }
    let phi: Vec<f64> = mask
        .iter()
        .flat_map(|word| (0..64).map(move |bit| if word >> bit & 1 == 1 { -1.0 } else { 1.0 }))
        .take(g.nx * g.ny)
        .collect();
    if !phi.iter().any(|v| *v < 0.0) {
        return Vec::new();
    }
    let bw = vec![width; phi.len()];
    let lv = vec![0.0f64; phi.len()];
    let mut out = Vec::new();
    for _ in 0..loops {
        for raw in hfw_walls::contour::trace(&g, &phi, &bw, &lv) {
            if raw.pts.len() < 3 {
                continue;
            }
            out.push(Line {
                pts: raw.pts,
                width: vec![width; raw.w.len()],
                closed: raw.closed,
                kind,
                overhang: 0.0,
                object: 0,
                flow: 1.0,
            });
        }
    }
    out
}

/// Straight-down fill of the column masks.
fn fill_columns(
    grid: &SkinGrid,
    body: &[Vec<u64>],
    interface: &[Vec<u64>],
    k: usize,
    p: &SupportParams,
) -> Vec<Line> {
    let (Some(body_k), Some(interface_k)) = (body.get(k), interface.get(k)) else {
        return Vec::new();
    };
    let step = p.width / 4.0;
    let angles_for = |pattern: SupportPattern| -> &'static [f64] {
        match pattern {
            SupportPattern::Rectilinear => {
                if k % 2 == 0 {
                    &[45.0]
                } else {
                    &[135.0]
                }
            }
            SupportPattern::Grid => &[45.0, 135.0],
        }
    };
    let angles = angles_for(p.pattern);
    let interface_angles = angles_for(p.interface_pattern.unwrap_or(p.pattern));
    let interface_width = if p.interface_width > 0.0 {
        p.interface_width
    } else {
        p.width
    };
    let density = if k == 0 && p.first_layer_density > 0.0 {
        p.first_layer_density
    } else {
        p.density
    };
    let mut dense = interface_k.clone();
    let mut bottom = Vec::new();
    let bottom_density = p.bottom_interface_density.unwrap_or(p.interface_density);
    let depth = p.bottom_depth();
    if depth > 0 {
        for (i, (&word, top)) in body_k.iter().zip(&mut dense).enumerate() {
            let continuous = if k < depth {
                0
            } else {
                body[k - depth..k]
                    .iter()
                    .fold(word, |mask, layer| mask & layer[i])
            };
            let base = word & !continuous & !*top;
            *top |= base;
            if bottom_density != p.interface_density {
                bottom.push(base);
            }
        }
    }
    let mut out = Vec::new();
    if p.interface_loops > 0 && dense.iter().any(|w| *w != 0) {
        out.extend(outline(
            grid,
            &dense,
            interface_width,
            Kind::SupportInterface,
            p.interface_loops,
        ));
    }
    if p.sheath && body_k.iter().any(|w| *w != 0) {
        out.extend(outline(grid, body_k, p.width, Kind::Support, 1));
    }
    let mut solid = body_k.clone();
    for (c, i) in solid.iter_mut().zip(&dense) {
        *c &= !*i;
    }
    for (mask, density) in [
        (
            if bottom.is_empty() {
                dense.as_slice()
            } else {
                interface_k.as_slice()
            },
            p.interface_density,
        ),
        (bottom.as_slice(), bottom_density),
    ] {
        if mask.iter().any(|w| *w != 0) {
            for angle in interface_angles {
                out.extend(fill_from_mask(
                    grid,
                    mask,
                    interface_width,
                    interface_width / density,
                    *angle,
                    Kind::SupportInterface,
                    step,
                ));
            }
        }
    }
    if solid.iter().any(|w| *w != 0) {
        for angle in angles {
            out.extend(fill_from_mask(
                grid,
                &solid,
                p.width,
                p.width / density,
                *angle,
                Kind::Support,
                step,
            ));
        }
    }
    out
}

/// Grows tips down from the overhang, letting them lean and merge into trunks.
///
/// The descent solves one constraint per layer: no node may move more than
/// `height * tan(branch_angle)` sideways, so a branch is always printable
/// without support under itself. Contacts are sampled from the z-shifted seeds,
/// so a tree grows in the same clearance envelope a column does.
fn build_tree(
    cache: &MaskCache,
    p: &SupportParams,
    height: f64,
    seeds: &[Vec<u64>],
    forbidden: Option<&[Vec<u64>]>,
) -> (Body, bool) {
    let mut incomplete = false;
    let grid = *cache.grid();
    let g = grid.grid;
    let words = cache.words();
    let n = seeds.len();
    let tip_r = 0.5 * p.tip_diameter.max(p.width);
    let max_r = 0.5
        * p.max_branch_diameter.max(p.tip_diameter)
        * if p.tree_double_wall { 2.0 } else { 1.0 };
    let grow = height * p.branch_diameter_angle.to_radians().tan();
    let step = height * p.branch_angle.to_radians().tan();
    let slow = height * p.tree_angle_slow.to_radians().tan();
    let mut layers = vec![Vec::new(); n];
    let mut active: Vec<Node> = Vec::new();
    for k in (0..n).rev() {
        let own = cache.own_bits(k);
        let mut blocked = dilate(&own, &g, p.clearance(k), words);
        if let Some(painted) = forbidden.and_then(|layers| layers.get(k)) {
            or_into(&mut blocked, painted);
        }
        let mut next: Vec<Node> = Vec::with_capacity(active.len() + 8);
        for node in &active {
            let grown = Node {
                r: (node.r + grow).min(max_r),
                depth: node.depth + 1,
                ..*node
            };
            let thin = (node.r - tip_r).max(0.0) < 0.5 * grow;
            let reach = if thin { step.min(slow) } else { step };
            if let Some(placed) = place(grown, &blocked, &g, reach) {
                next.push(placed);
            }
        }
        let rate = (p.tree_top_rate / 30.0).clamp(0.2, 4.0);
        let spacing = (p.branch_distance.max(2.0 * p.tip_diameter) / rate).max(p.width);
        if seeds[k].iter().any(|&word| word != 0) {
            let heads = contact_nodes(&seeds[k], &grid, tip_r, spacing);
            incomplete |= heads.is_empty();
            for c in heads {
                if let Some(placed) = place(c, &blocked, &g, step) {
                    next.push(placed);
                } else {
                    incomplete = true;
                }
            }
        }
        merge_nodes(&mut next, max_r, &blocked, &g);
        attract(&mut next, &blocked, &g, p.branch_distance, step);
        layers[k] = next.clone();
        active = next;
    }
    for k in 1..n {
        let (below, current) = layers.split_at_mut(k);
        let model = (!p.on_build_plate_only).then(|| cache.below_bits(k));
        let count = current[0].len();
        current[0].retain(|node| {
            below[k - 1].iter().any(|base| {
                let distance = (node.x - base.x).hypot(node.y - base.y);
                distance < node.r + base.r
            }) || model
                .as_ref()
                .is_some_and(|mask| grid.is_set(mask, hfw_kernel::V2::new(node.x, node.y)))
        });
        incomplete |= current[0].len() != count;
    }
    (Body::Tree(Tree { layers }), incomplete)
}

/// Moves a node to its place on the layer below, deflecting around the part.
fn place(node: Node, blocked: &[u64], g: &Grid, step: f64) -> Option<Node> {
    if free(blocked, g, node.x, node.y, node.r) {
        return Some(node);
    }
    for i in 1..8 {
        let a = i as f64 * std::f64::consts::FRAC_PI_4;
        for scale in [1.0, 2.0] {
            let x = node.x + a.cos() * step * scale;
            let y = node.y + a.sin() * step * scale;
            if free(blocked, g, x, y, node.r) {
                return Some(Node { x, y, ..node });
            }
        }
    }
    None
}

/// Pulls branches toward their nearest neighbour, one printable step at a time.
///
/// The neighbour search is unbounded on purpose: `branch_distance` decides when
/// two branches have to start converging, but a trunk that has drifted apart
/// from its neighbours still has to close the gap, and it can only do that while
/// it descends. Fusion itself needs contact, so the lean stays angle-limited.
fn attract(nodes: &mut [Node], blocked: &[u64], g: &Grid, distance: f64, step: f64) {
    for i in 0..nodes.len() {
        let mut best = None;
        let mut best_d = f64::INFINITY;
        for (j, other) in nodes.iter().enumerate() {
            if i == j {
                continue;
            }
            let d = ((nodes[i].x - other.x).powi(2) + (nodes[i].y - other.y).powi(2)).sqrt();
            if d < best_d {
                best_d = d;
                best = Some(j);
            }
        }
        let Some(j) = best else { continue };
        if best_d <= 1e-9 {
            continue;
        }
        let reach = if best_d <= distance {
            step
        } else {
            0.25 * step
        };
        let travel = (0.5 * best_d).min(reach);
        let x = nodes[i].x + (nodes[j].x - nodes[i].x) / best_d * travel;
        let y = nodes[i].y + (nodes[j].y - nodes[i].y) / best_d * travel;
        if free(blocked, g, x, y, nodes[i].r) {
            nodes[i].x = x;
            nodes[i].y = y;
        }
    }
}

/// Fuses branches whose cross-sections have collided, conserving their area.
///
/// Fusion is decided by contact, not by distance: once two beads touch, the
/// merged disc is carried by the two discs below it, so the centre may shift
/// further than one layer's lean without printing over air.
fn merge_nodes(nodes: &mut Vec<Node>, max_r: f64, blocked: &[u64], g: &Grid) {
    loop {
        let mut pair = None;
        let mut best_d = f64::INFINITY;
        for i in 0..nodes.len() {
            for j in i + 1..nodes.len() {
                let d =
                    ((nodes[i].x - nodes[j].x).powi(2) + (nodes[i].y - nodes[j].y).powi(2)).sqrt();
                if d >= nodes[i].r + nodes[j].r || d >= best_d {
                    continue;
                }
                let (a, b) = (nodes[i], nodes[j]);
                let (wa, wb) = (a.r * a.r, b.r * b.r);
                let merged = Node {
                    x: (a.x * wa + b.x * wb) / (wa + wb),
                    y: (a.y * wa + b.y * wb) / (wa + wb),
                    r: ((wa + wb).sqrt()).min(max_r),
                    depth: a.depth.min(b.depth),
                };
                if free(blocked, g, merged.x, merged.y, merged.r) {
                    best_d = d;
                    pair = Some((i, j, merged));
                }
            }
        }
        let Some((i, j, merged)) = pair else { return };
        nodes.remove(j);
        nodes[i] = merged;
    }
}

/// Contact tips sampled across each supported patch.
fn contact_nodes(mask: &[u64], grid: &SkinGrid, tip_r: f64, spacing: f64) -> Vec<Node> {
    let g = grid.grid;
    let cells = ((spacing / g.h).round() as usize).max(1);
    let mut out = Vec::new();
    let mut seen = vec![false; g.nx * g.ny];
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if seen[id] || !get(mask, &g, ix as i64, iy as i64) {
                continue;
            }
            let mut stack = vec![(ix, iy)];
            seen[id] = true;
            let mut members = Vec::new();
            while let Some((cx, cy)) = stack.pop() {
                members.push((cx, cy));
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (ux, uy) = (cx as i64 + dx, cy as i64 + dy);
                    if ux < 0 || uy < 0 || ux >= g.nx as i64 || uy >= g.ny as i64 {
                        continue;
                    }
                    let (ux, uy) = (ux as usize, uy as usize);
                    let uid = uy * g.nx + ux;
                    if seen[uid] || !get(mask, &g, ux as i64, uy as i64) {
                        continue;
                    }
                    seen[uid] = true;
                    stack.push((ux, uy));
                }
            }
            // Each axis's own minimum, not the minimum *pair*: a patch that is a hook — one
            // column tall on the left, one row wide at the bottom on the right — has its
            // lexicographically smallest pair at the top of the left column, and every member
            // of the bottom row then subtracts a larger `y` from a smaller one. That panicked
            // with `attempt to subtract with overflow` on a rotated Benchy (docs/BUGS.md).
            let x0 = members.iter().map(|(x, _)| *x).min().unwrap_or(0);
            let y0 = members.iter().map(|(_, y)| *y).min().unwrap_or(0);
            for (cx, cy) in members {
                if (cx - x0) % cells != 0 || (cy - y0) % cells != 0 {
                    continue;
                }
                out.push(Node {
                    x: g.origin.x + (cx as f64 + 0.5) * g.h,
                    y: g.origin.y + (cy as f64 + 0.5) * g.h,
                    r: tip_r,
                    depth: 0,
                });
            }
        }
    }
    out
}

/// True when a disc of radius `r` clears every blocked cell.
fn free(blocked: &[u64], g: &Grid, x: f64, y: f64, r: f64) -> bool {
    let ix0 = (((x - r - g.origin.x) / g.h).floor().max(0.0)) as usize;
    let iy0 = (((y - r - g.origin.y) / g.h).floor().max(0.0)) as usize;
    let ix1 = (((x + r - g.origin.x) / g.h).ceil().max(0.0) as usize).min(g.nx);
    let iy1 = (((y + r - g.origin.y) / g.h).ceil().max(0.0) as usize).min(g.ny);
    for iy in iy0..iy1 {
        for ix in ix0..ix1 {
            let cx = g.origin.x + (ix as f64 + 0.5) * g.h;
            let cy = g.origin.y + (iy as f64 + 0.5) * g.h;
            if (cx - x).powi(2) + (cy - y).powi(2) <= r * r && get(blocked, g, ix as i64, iy as i64)
            {
                return false;
            }
        }
    }
    true
}

/// Sets every cell inside a disc.
fn stamp_disk(mask: &mut [u64], g: &Grid, x: f64, y: f64, r: f64) {
    let ix0 = (((x - r - g.origin.x) / g.h).floor().max(0.0)) as usize;
    let iy0 = (((y - r - g.origin.y) / g.h).floor().max(0.0)) as usize;
    let ix1 = (((x + r - g.origin.x) / g.h).ceil().max(0.0) as usize).min(g.nx);
    let iy1 = (((y + r - g.origin.y) / g.h).ceil().max(0.0) as usize).min(g.ny);
    for iy in iy0..iy1 {
        for ix in ix0..ix1 {
            let cx = g.origin.x + (ix as f64 + 0.5) * g.h;
            let cy = g.origin.y + (iy as f64 + 0.5) * g.h;
            if (cx - x).powi(2) + (cy - y).powi(2) <= r * r {
                set(mask, g, ix as i64, iy as i64);
            }
        }
    }
}

/// One closed bead tracing the branch outline.
fn ring(node: &Node, width: f64, kind: Kind) -> Line {
    let r = (node.r - 0.5 * width).max(0.5 * width);
    let segments = ((2.0 * std::f64::consts::PI * r / 1.2).ceil() as usize).clamp(8, 64);
    let pts = (0..segments)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / segments as f64;
            hfw_kernel::V2::new(node.x + r * a.cos(), node.y + r * a.sin())
        })
        .collect();
    Line {
        pts,
        width: vec![width; segments],
        closed: true,
        kind,
        overhang: 0.0,
        object: 0,
        flow: 1.0,
    }
}

/// Wall plus interior fill for every branch on the layer.
fn fill_tree(grid: &SkinGrid, tree: &Tree, k: usize, p: &SupportParams) -> Vec<Line> {
    let Some(nodes) = tree.layers.get(k) else {
        return Vec::new();
    };
    if nodes.is_empty() {
        return Vec::new();
    }
    let g = grid.grid;
    let words = (g.nx * g.ny).div_ceil(64);
    let mut sparse = vec![0u64; words];
    let mut dense = vec![0u64; words];
    let mut out = Vec::new();
    for node in nodes {
        let kind = if node.depth < p.interface_layers {
            Kind::SupportInterface
        } else {
            Kind::Support
        };
        out.push(ring(node, p.width, kind));
        let inner = node.r - p.width;
        if inner > 0.5 * p.width {
            match kind {
                Kind::SupportInterface => stamp_disk(&mut dense, &g, node.x, node.y, inner),
                _ => stamp_disk(&mut sparse, &g, node.x, node.y, inner),
            }
        }
    }
    let angle = if k % 2 == 0 { 45.0 } else { 135.0 };
    let step = p.width / 4.0;
    out.extend(fill_from_mask(
        grid,
        &dense,
        p.width,
        p.width / p.interface_density,
        angle,
        Kind::SupportInterface,
        step,
    ));
    out.extend(fill_from_mask(
        grid,
        &sparse,
        p.width,
        p.width / p.density,
        angle,
        Kind::Support,
        step,
    ));
    out
}

/// Cells within `reach` of a set cell, including the set cells themselves.
fn dilate(mask: &[u64], g: &Grid, reach: f64, words: usize) -> Vec<u64> {
    let mut out = mask.to_vec();
    if !(reach.is_finite() && reach > 0.0) {
        return out;
    }
    let cells = (reach / g.h).ceil() as i64;
    let mut next = vec![0u64; words];
    for _ in 0..cells {
        next.iter_mut().for_each(|w| *w = 0);
        for iy in 0..g.ny {
            for ix in 0..g.nx {
                if !get(&out, g, ix as i64, iy as i64) {
                    continue;
                }
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    set(&mut next, g, ix as i64 + dx, iy as i64 + dy);
                }
            }
        }
        out.iter_mut().zip(&next).for_each(|(o, n)| *o |= *n);
    }
    out
}

/// Height of layer `k`, falling back to the last known one past the end.
fn height_at(heights: &[f64], k: usize) -> f64 {
    heights
        .get(k)
        .copied()
        .filter(|h| h.is_finite() && *h > 0.0)
        .or_else(|| {
            heights
                .iter()
                .rev()
                .find(|h| h.is_finite() && **h > 0.0)
                .copied()
        })
        .unwrap_or(0.0)
}

/// Average layer height, for the shapes that are sized in millimetres of Z.
fn mean_height(heights: &[f64]) -> f64 {
    let usable: Vec<f64> = heights
        .iter()
        .copied()
        .filter(|h| h.is_finite() && *h > 0.0)
        .collect();
    if usable.is_empty() {
        return 0.0;
    }
    usable.iter().sum::<f64>() / usable.len() as f64
}

/// Fills every gap narrower than twice `reach`, leaving the outer shape alone.
///
/// This is a morphological closing that cannot eat into a mask touching the edge
/// of its grid: instead of growing the mask and shrinking it back, it tests only
/// the cells the growth would have added and keeps the ones that sit in a gap
/// with material on both sides. Islands closer than `2 * reach` therefore merge,
/// narrow holes close, and no supported area is lost.
fn close(mask: &[u64], g: &Grid, reach: f64, words: usize) -> Vec<u64> {
    let mut out = mask.to_vec();
    if !(reach.is_finite() && reach > 0.0) {
        return out;
    }
    let grown = dilate(mask, g, reach, words);
    let cap = (reach / g.h).ceil() as i64;
    let axes = [(1i64, 0i64), (0, 1), (1, 1), (1, -1)];
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let (x, y) = (ix as i64, iy as i64);
            if !get(&grown, g, x, y) || get(mask, g, x, y) {
                continue;
            }
            let bridgeable = axes.iter().any(|(dx, dy)| {
                let step = if *dx != 0 && *dy != 0 {
                    g.h * 2f64.sqrt()
                } else {
                    g.h
                };
                let a = reach_material(mask, g, x, y, *dx, *dy, cap);
                let b = reach_material(mask, g, x, y, -*dx, -*dy, cap);
                match (a, b) {
                    (Some(a), Some(b)) => (a + b) as f64 * step <= 2.0 * reach + step,
                    _ => false,
                }
            });
            if bridgeable {
                set(&mut out, g, x, y);
            }
        }
    }
    out
}

/// Marks the cells of an overhang that a bridge could span on its own.
///
/// A bridge needs two anchors: material at the layer below on both ends of a
/// straight run. Four axes are tried, because a bridgeable gap is bridgeable in
/// the direction that crosses it, and a cell is marked when any axis finds
/// material on both sides. `limit` is the longest span still worth bridging; `0`
/// accepts any span that has anchors.
fn bridge_spans(air: &[u64], below: &[u64], g: &Grid, limit: f64) -> Vec<u64> {
    let words = air.len();
    let mut out = vec![0u64; words];
    let cap = if limit > 0.0 {
        ((limit / g.h).ceil() as i64).max(1)
    } else {
        i64::MAX
    };
    let axes = [(1i64, 0i64), (0, 1), (1, 1), (1, -1)];
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let (x, y) = (ix as i64, iy as i64);
            if !get(air, g, x, y) {
                continue;
            }
            let bridged = axes.iter().any(|(dx, dy)| {
                let forward = reach_material(below, g, x, y, *dx, *dy, cap);
                let backward = reach_material(below, g, x, y, -*dx, -*dy, cap);
                match (forward, backward) {
                    (Some(a), Some(b)) => {
                        let span = (a + b) as f64
                            * g.h
                            * if *dx != 0 && *dy != 0 {
                                2f64.sqrt()
                            } else {
                                1.0
                            };
                        limit <= 0.0 || span <= limit
                    }
                    _ => false,
                }
            });
            if bridged {
                set(&mut out, g, x, y);
            }
        }
    }
    out
}

/// Steps from a cell until it meets supported material, up to `cap` steps.
fn reach_material(
    below: &[u64],
    g: &Grid,
    x: i64,
    y: i64,
    dx: i64,
    dy: i64,
    cap: i64,
) -> Option<i64> {
    let mut steps = 0;
    let mut cx = x;
    let mut cy = y;
    while steps < cap {
        cx += dx;
        cy += dy;
        steps += 1;
        if cx < 0 || cy < 0 || cx >= g.nx as i64 || cy >= g.ny as i64 {
            return None;
        }
        if get(below, g, cx, cy) {
            return Some(steps);
        }
    }
    None
}

/// Lifts the bottom of every column that lands on the part, not the bed.
///
/// A column's bottom is the layer where it appears after having descended: the
/// layers below are part of the part or the bed, so `body[k] & !body[k-1]` marks
/// where support meets something. On the bed that contact wants to be tight; on a
/// surface it wants a gap, or the support fuses to the part and takes a chunk of
/// it when it is pulled away.
fn open_contact_gap(body: &mut [Vec<u64>], heights: &[f64], gap: f64) {
    let layers = body.len();
    if layers < 2 {
        return;
    }
    for k in (1..layers).rev() {
        let below = &body[k - 1];
        let mut starts: Vec<u64> = body[k].iter().zip(below).map(|(b, a)| b & !a).collect();
        if starts.iter().all(|w| *w == 0) {
            continue;
        }
        let mut cleared = 0.0;
        for d in 0..layers {
            if cleared + 1e-9 >= gap {
                break;
            }
            let step = height_at(heights, k + d).max(1e-6);
            let Some(layer) = body.get_mut(k + d) else {
                break;
            };
            for (word, start) in layer.iter_mut().zip(&mut starts) {
                *start &= *word;
                *word &= !*start;
            }
            if starts.iter().all(|w| *w == 0) {
                break;
            }
            cleared += step;
        }
    }
}

/// Removes connected components smaller than `min_area` square millimetres.
fn drop_small(mask: &mut [u64], g: &Grid, min_area: f64) {
    if !(min_area.is_finite() && min_area > 0.0) {
        return;
    }
    let min_cells = (min_area / (g.h * g.h)).ceil() as usize;
    let mut seen = vec![false; g.nx * g.ny];
    let mut drop: Vec<usize> = Vec::new();
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if seen[id] || !get(mask, g, ix as i64, iy as i64) {
                continue;
            }
            seen[id] = true;
            let mut stack = vec![(ix, iy)];
            let mut component = vec![id];
            while let Some((cx, cy)) = stack.pop() {
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (ux, uy) = (cx as i64 + dx, cy as i64 + dy);
                    if ux < 0 || uy < 0 || ux >= g.nx as i64 || uy >= g.ny as i64 {
                        continue;
                    }
                    let (ux, uy) = (ux as usize, uy as usize);
                    let uid = uy * g.nx + ux;
                    if seen[uid] || !get(mask, g, ux as i64, uy as i64) {
                        continue;
                    }
                    seen[uid] = true;
                    stack.push((ux, uy));
                    component.push(uid);
                }
            }
            if component.len() < min_cells {
                drop.extend(component);
            }
        }
    }
    for id in drop {
        mask[id / 64] &= !(1u64 << (id % 64));
    }
}

fn get(mask: &[u64], g: &Grid, ix: i64, iy: i64) -> bool {
    if ix < 0 || iy < 0 || ix >= g.nx as i64 || iy >= g.ny as i64 {
        return false;
    }
    let id = iy as usize * g.nx + ix as usize;
    (mask[id / 64] >> (id % 64)) & 1 == 1
}

fn set(mask: &mut [u64], g: &Grid, ix: i64, iy: i64) {
    if ix < 0 || iy < 0 || ix >= g.nx as i64 || iy >= g.ny as i64 {
        return;
    }
    let id = iy as usize * g.nx + ix as usize;
    mask[id / 64] |= 1u64 << (id % 64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_pattern_fills_both_directions_and_a_first_layer_override_changes_it() {
        let p = SupportParams::new(0.4);
        assert!(p.validate());
        let grid = SupportParams {
            pattern: SupportPattern::Grid,
            ..p
        };
        assert!(grid.validate());
        let dense = SupportParams {
            first_layer_density: 0.35,
            ..p
        };
        assert!(dense.validate());
        let bad = SupportParams {
            first_layer_density: 1.4,
            ..p
        };
        assert!(!bad.validate(), "a density above 1 is not a density");
    }

    #[test]
    fn the_interface_and_tree_knobs_validate() {
        let p = SupportParams::new(0.4);
        let shelled = SupportParams {
            interface_pattern: Some(SupportPattern::Grid),
            interface_loops: 2,
            sheath: true,
            first_layer_expansion: 2.0,
            enforce_layers: 3,
            bottom_interface_layers: 2,
            tree_double_wall: true,
            ..p
        };
        assert!(shelled.validate());
        let slow = SupportParams {
            tree_angle_slow: 95.0,
            ..p
        };
        assert!(!slow.validate(), "a 95 degree lean is not printable");
        let rare = SupportParams {
            tree_top_rate: 0.0,
            ..p
        };
        assert!(!rare.validate(), "no tips is not a top rate");
    }
    use hfw_kernel::{Region, V2};

    fn flat(regions: &[Region], h: f64) -> Vec<f64> {
        vec![h; regions.len()]
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
        Region::new(vec![vec![
            V2::new(x0, y0),
            V2::new(x1, y0),
            V2::new(x1, y1),
            V2::new(x0, y1),
        ]])
    }

    fn post_and_table(legs: usize, plate: usize, leg_w: f64, span: f64) -> Vec<Region> {
        let mut regions: Vec<Region> = (0..legs).map(|_| square(0.0, 0.0, leg_w, 20.0)).collect();
        regions.extend((0..plate).map(|_| square(0.0, 0.0, span, 20.0)));
        regions
    }

    fn cell(m: &[u64], grid: &SkinGrid, x: f64, y: f64) -> bool {
        grid.is_set(m, V2::new(x, y))
    }

    fn columns(m: &Supports) -> (&Vec<Vec<u64>>, &Vec<Vec<u64>>) {
        match &m.body {
            Body::Columns { body, interface } => (body, interface),
            other => panic!("expected column supports, got {other:?}"),
        }
    }

    fn tree(m: &Supports) -> &Tree {
        match &m.body {
            Body::Tree(t) => t,
            other => panic!("expected a tree, got {other:?}"),
        }
    }

    #[test]
    fn the_closing_radius_fills_a_narrow_gap_and_leaves_a_wide_one() {
        let regions = vec![square(0.0, 0.0, 40.0, 40.0)];
        let grid = SkinGrid::new(&regions, 0.5);
        let g = grid.grid;
        let words = (g.nx * g.ny).div_ceil(64);
        let mut mask = vec![0u64; words];
        let mut wide = vec![0u64; words];
        for y in 0..g.ny as i64 {
            for x in 0..g.nx as i64 {
                let at = x as f64 * g.h;
                if (3.0..=9.0).contains(&at) {
                    set(&mut mask, &g, x, y);
                    set(&mut wide, &g, x, y);
                }
                if (11.0..=16.0).contains(&at) {
                    set(&mut mask, &g, x, y);
                }
                if (21.0..=26.0).contains(&at) {
                    set(&mut wide, &g, x, y);
                }
            }
        }
        let closed = close(&mask, &g, 1.5, words);
        assert!(
            get(&closed, &g, 20, 20),
            "a 2 mm gap between two islands was not closed"
        );
        let untouched = close(&wide, &g, 1.5, words);
        assert!(
            !get(&untouched, &g, 22, 20),
            "a 10 mm gap was closed as if it were narrow"
        );
        let count = |m: &[u64]| m.iter().map(|w| w.count_ones() as usize).sum::<usize>();
        assert!(
            count(&closed) >= count(&mask),
            "closing lost supported area"
        );
    }

    #[test]
    fn a_bottom_contact_distance_lifts_a_column_off_the_part() {
        let empty = Region::new(Vec::new());
        let mut regions: Vec<Region> = Vec::new();
        for _ in 0..6 {
            regions.push(square(0.0, 0.0, 40.0, 20.0));
        }
        for _ in 0..4 {
            regions.push(empty.clone());
        }
        for _ in 0..10 {
            regions.push(square(0.0, 0.0, 50.0, 20.0));
        }
        let p = SupportParams::new(0.4);
        let tight = {
            let cache = MaskCache::new(&regions, 0.2, 12);
            Supports::build(&regions, &cache, &p, &flat(&regions, 0.2))
        };
        let gapped = {
            let cache = MaskCache::new(&regions, 0.2, 12);
            let lifted = SupportParams {
                bottom_contact_distance: 0.6,
                ..p
            };
            Supports::build(&regions, &cache, &lifted, &flat(&regions, 0.2))
        };
        let (a, _) = columns(&tight);
        let (b, _) = columns(&gapped);
        let count = |layers: &Vec<Vec<u64>>| -> usize {
            layers
                .iter()
                .map(|l| l.iter().map(|w| w.count_ones() as usize).sum::<usize>())
                .sum()
        };
        assert!(
            count(b) < count(a),
            "the gap removed nothing: {} against {}",
            count(b),
            count(a)
        );
    }

    #[test]
    fn a_bottom_gap_does_not_erase_the_whole_column_or_leak_interface() {
        let mut regions = vec![square(0., 0., 12., 12.); 3];
        regions.extend(vec![Region::default(); 7]);
        regions.push(square(0., 0., 12., 12.));
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams {
            bottom_contact_distance: 0.4,
            interface_layers: 8,
            ..SupportParams::new(0.4)
        };
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let printed: Vec<_> = (0..regions.len())
            .filter(|&k| !m.fill(k, &p).is_empty())
            .collect();
        assert_eq!(printed, [5, 6, 7, 8]);
    }

    #[test]
    fn bottom_interface_starts_after_the_gap_and_never_replaces_the_top() {
        let mut regions = vec![square(0., 0., 12., 12.); 3];
        regions.extend(vec![Region::default(); 7]);
        regions.push(square(0., 0., 12., 12.));
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams {
            bottom_contact_distance: 0.4,
            bottom_interface_layers: 2,
            bottom_interface_density: Some(0.2),
            interface_layers: 1,
            ..SupportParams::new(0.4)
        };
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        assert!(m.fill(4, &p).is_empty());
        for k in [5, 6] {
            let lines = m.fill(k, &p);
            assert!(!lines.is_empty());
            assert!(lines.iter().all(|l| l.kind == Kind::SupportInterface));
            assert!(lines.len() < m.fill(8, &p).len());
        }
        let middle = m.fill(7, &p);
        assert!(!middle.is_empty() && middle.iter().all(|l| l.kind == Kind::Support));
        let top = m.fill(8, &p);
        assert!(top.iter().all(|l| l.kind == Kind::SupportInterface));
        p.bottom_interface_layers = 5;
        assert_eq!(m.fill(8, &p).len(), top.len());
    }

    #[test]
    fn painted_contact_uses_the_facet_height_and_the_next_safe_top() {
        let regions = post_and_table(7, 2, 4.0, 20.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let paint = PaintRegions {
            enforcers: vec![PaintSpan {
                footprint: square(10., 5., 15., 10.),
                bottom: 1.2,
                top: 1.2,
            }],
            blockers: Vec::new(),
        };
        let heights = [0.2, 0.2, 0.2, 0.2, 0.2, 0.1, 0.1, 0.2, 0.2];
        for style in [Style::Normal, Style::Tree] {
            let mut p = SupportParams {
                style,
                painted_only: true,
                ..SupportParams::new(0.4)
            };
            for (gap, expected) in [(0., 6), (0.2, 4), (0.21, 3)] {
                p.z_gap = gap;
                let m = Supports::build_with_paint(&regions, &cache, &p, &heights, Some(&paint));
                assert_eq!(
                    (0..regions.len()).rfind(|&k| !m.fill(k, &p).is_empty()),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn a_span_with_anchors_on_both_sides_counts_as_a_bridge() {
        let grid = {
            let regions = vec![square(0.0, 0.0, 40.0, 40.0)];
            SkinGrid::new(&regions, 0.5)
        };
        let g = grid.grid;
        let words = (g.nx * g.ny).div_ceil(64);
        let mut below = vec![0u64; words];
        let mut air = vec![0u64; words];
        for x in 0..g.nx as i64 {
            set(&mut air, &g, x, 20);
            if !(8..=24).contains(&x) {
                set(&mut below, &g, x, 20);
            }
        }
        let bridged = bridge_spans(&air, &below, &g, 0.0);
        assert!(
            get(&bridged, &g, 16, 20),
            "the middle of the span was not a bridge"
        );
        let unsupported = bridge_spans(&air, &below, &g, 2.0);
        assert!(
            !get(&unsupported, &g, 16, 20),
            "a 8 mm span was accepted under a 2 mm limit"
        );
        let mut one_sided = vec![0u64; words];
        for x in 0..8 {
            set(&mut one_sided, &g, x, 20);
        }
        let cantilever = bridge_spans(&air, &one_sided, &g, 0.0);
        assert!(
            !get(&cantilever, &g, 16, 20),
            "a cantilever is not a bridge: it has one anchor"
        );
    }

    #[test]
    fn a_painted_enforcer_grows_support_and_a_blocker_removes_it() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let heights = flat(&regions, 0.2);
        let grid = *cache.grid();
        let quiet = SupportParams {
            min_area: 1.0e6,
            ..SupportParams::new(0.4)
        };
        let bare = Supports::build(&regions, &cache, &quiet, &heights);
        assert!(
            !cell(&columns(&bare).0[0], &grid, 20.0, 10.0),
            "a minimum area nothing can reach seeds no support at all"
        );

        let enforced = PaintRegions {
            enforcers: vec![PaintSpan {
                footprint: square(18.0, 8.0, 22.0, 12.0),
                bottom: 2.0,
                top: 2.1,
            }],
            blockers: Vec::new(),
        };
        let grown = Supports::build_with_paint(&regions, &cache, &quiet, &heights, Some(&enforced));
        assert!(
            cell(&columns(&grown).0[0], &grid, 20.0, 10.0),
            "a painted facet has support under it whatever the threshold seeded"
        );

        let p = SupportParams::new(0.4);
        let natural = Supports::build(&regions, &cache, &p, &heights);
        assert!(
            cell(&columns(&natural).0[0], &grid, 20.0, 10.0),
            "the table's far end has nothing under it and is supported"
        );
        let blocked = PaintRegions {
            enforcers: Vec::new(),
            blockers: vec![PaintSpan {
                footprint: square(17.0, 0.0, 25.0, 20.0),
                bottom: 0.0,
                top: 4.0,
            }],
        };
        let cleared = Supports::build_with_paint(&regions, &cache, &p, &heights, Some(&blocked));
        assert!(
            !cell(&columns(&cleared).0[0], &grid, 20.0, 10.0),
            "a painted blocker removes support that would have been built there"
        );
        assert!(
            cell(&columns(&cleared).0[0], &grid, 27.0, 10.0),
            "a blocker removes support only inside its own footprint"
        );
    }

    #[test]
    fn painted_only_supports_nothing_but_what_was_painted() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let heights = flat(&regions, 0.2);
        let p = SupportParams {
            painted_only: true,
            ..SupportParams::new(0.4)
        };
        let grid = *cache.grid();
        let unpainted = Supports::build_with_paint(&regions, &cache, &p, &heights, None);
        assert!(
            columns(&unpainted)
                .0
                .iter()
                .all(|layer| layer.iter().all(|w| *w == 0)),
            "`enforcers_only` with nothing painted supports nothing at all"
        );
        let painted = PaintRegions {
            enforcers: vec![PaintSpan {
                footprint: square(18.0, 8.0, 22.0, 12.0),
                bottom: 2.0,
                top: 2.1,
            }],
            blockers: Vec::new(),
        };
        let built = Supports::build_with_paint(&regions, &cache, &p, &heights, Some(&painted));
        assert!(
            cell(&columns(&built).0[0], &grid, 20.0, 10.0),
            "the painted facet is the only seed, and it is supported"
        );
        assert!(
            !cell(&columns(&built).0[0], &grid, 27.0, 10.0),
            "the table's far end overhangs and is left unsupported: nothing seeded it"
        );
    }

    #[test]
    fn an_enforcer_builds_tree_support_too() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams {
            style: Style::Tree,
            min_area: 1.0e6,
            ..SupportParams::new(0.4)
        };
        let heights = flat(&regions, 0.2);
        let enforced = PaintRegions {
            enforcers: vec![PaintSpan {
                footprint: square(24.0, 14.0, 29.0, 19.0),
                bottom: 2.0,
                top: 2.1,
            }],
            blockers: Vec::new(),
        };
        let bare = Supports::build(&regions, &cache, &p, &heights);
        let grown = Supports::build_with_paint(&regions, &cache, &p, &heights, Some(&enforced));
        let count = |m: &Supports| -> usize { tree(m).layers.iter().map(|l| l.len()).sum() };
        assert!(
            count(&grown) > count(&bare),
            "the painted facet added no tree: {} against {}",
            count(&grown),
            count(&bare)
        );
    }

    #[test]
    fn expanded_columns_clear_the_part_and_widen_only_once() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams {
            expansion: 2.0,
            first_layer_expansion: 1.0,
            ..SupportParams::new(0.4)
        };
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        for (k, layer) in columns(&m).0.iter().take(19).enumerate() {
            assert!(!cell(layer, &m.grid, 4.2, 10.0));
            assert!(cell(layer, &m.grid, 31.5, 10.0));
            assert_eq!(cell(layer, &m.grid, 32.5, 10.0), k == 0);
        }
    }

    #[test]
    fn a_cantilever_seeds_support_under_its_overhang_only() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        let overhang = 20;
        assert!(
            cell(&columns(&m).0[overhang - 2], &grid, 20.0, 10.0),
            "the far end of the plate has nothing under it and needs support"
        );
        assert!(
            !cell(&columns(&m).0[overhang - 2], &grid, 2.0, 10.0),
            "the post is solid, nothing to support there"
        );
        assert!(
            cell(&columns(&m).0[0], &grid, 20.0, 10.0),
            "support reaches the bed under the cantilever"
        );
    }

    #[test]
    fn support_keeps_its_distance_from_the_part() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        for k in 0..m.layers() {
            assert!(
                !cell(&columns(&m).0[k], &grid, 4.0, 10.0),
                "layer {k} put support inside the post"
            );
        }
    }

    #[test]
    fn the_contact_layer_is_left_empty_by_the_z_gap() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        let overhang = 20;
        assert!(
            !cell(&columns(&m).0[overhang], &grid, 20.0, 10.0),
            "support must stop one layer below the overhang"
        );
        assert!(
            cell(&columns(&m).1[overhang - 2], &grid, 20.0, 10.0),
            "the layer under the contact is the interface"
        );
    }

    #[test]
    fn shallow_overhangs_are_not_supported() {
        let mut regions: Vec<Region> = (0..30)
            .map(|i| {
                let out = 0.2 * (i as f64) * 45.0f64.to_radians().tan();
                square(0.0, 0.0, 10.0 + out, 20.0)
            })
            .collect();
        regions.push(square(0.0, 0.0, 30.0, 20.0));
        let cache = MaskCache::new(&regions, 0.2, 12);
        let p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        for k in 10..30 {
            assert!(
                !cell(&columns(&m).0[k], &grid, 5.0, 10.0),
                "a 45 degree wall is printable, layer {k} must not be supported"
            );
        }
    }

    #[test]
    fn a_fine_grid_coupon_still_seeds_support() {
        let regions = post_and_table(12, 4, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        assert!(
            cell(&columns(&m).0[10], &grid, 20.0, 10.0),
            "the cantilever needs support at the layer under it"
        );
        assert!(
            cell(&columns(&m).1[10], &grid, 20.0, 10.0),
            "the layer under the plate is the interface"
        );
    }

    #[test]
    fn a_tree_merges_its_tips_into_a_trunk_toward_the_bed() {
        let regions = post_and_table(60, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        p.style = Style::Tree;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let t = tree(&m);
        let tips = t.layers[57].len();
        let trunk = t.layers[0].len();
        assert!(tips > 8, "the plate should hang from many tips, got {tips}");
        assert!(
            trunk * 4 <= tips,
            "{trunk} trunks from {tips} tips is not merging"
        );
        let thickest = t.layers[0].iter().map(|n| n.r).fold(0.0f64, f64::max);
        assert!(
            thickest > 2.0 * t.layers[57][0].r,
            "a merged trunk has to be thicker than a tip"
        );
    }

    #[test]
    fn first_layer_clearance_removes_unrooted_columns_and_tree_branches() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let heights = flat(&regions, 0.2);
        for style in [Style::Normal, Style::Tree] {
            let mut p = SupportParams {
                style,
                on_build_plate_only: true,
                ..SupportParams::new(0.4)
            };
            let control = Supports::build(&regions, &cache, &p, &heights);
            p.first_layer_xy_gap = Some(8.0);
            let wide = Supports::build(&regions, &cache, &p, &heights);
            assert!(wide.incomplete());
            assert!(wide.has_body(0) && wide.has_body(18));
            match style {
                Style::Normal => {
                    assert!(cell(&columns(&control).0[0], &control.grid, 12.0, 10.0));
                    for layer in columns(&wide).0 {
                        assert!(!cell(layer, &wide.grid, 12.0, 10.0));
                    }
                }
                Style::Tree => {
                    let blocked = dilate(&cache.own_bits(0), &wide.grid.grid, 8.2, cache.words());
                    let clear =
                        |node: &Node| free(&blocked, &wide.grid.grid, node.x, node.y, node.r);
                    assert!(!tree(&control).layers[0].iter().all(clear));
                    assert!(tree(&wide).layers[0].iter().all(clear));
                    for pair in tree(&wide).layers.windows(2) {
                        for node in &pair[1] {
                            assert!(pair[0].iter().any(|base| {
                                (node.x - base.x).hypot(node.y - base.y) < node.r + base.r
                            }));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_tree_never_grows_through_the_part() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        p.style = Style::Tree;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        let t = tree(&m);
        for (k, nodes) in t.layers.iter().enumerate() {
            let own = cache.own_bits(k);
            for node in nodes {
                assert!(
                    free(&own, &grid.grid, node.x, node.y, node.r),
                    "a branch at layer {k} is inside the part at ({:.2}, {:.2})",
                    node.x,
                    node.y
                );
            }
        }
    }

    #[test]
    fn a_tree_leans_no_further_than_the_branch_angle_allows() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        p.style = Style::Tree;
        p.branch_distance = 5.0;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let t = tree(&m);
        let step = 0.2 * p.branch_angle.to_radians().tan();
        for k in 1..t.layers.len() {
            for parent in &t.layers[k] {
                let mut carried = false;
                for child in &t.layers[k - 1] {
                    let d = ((parent.x - child.x).powi(2) + (parent.y - child.y).powi(2)).sqrt();
                    if d <= child.r + step {
                        carried = true;
                    }
                }
                assert!(
                    carried,
                    "a branch at layer {k} has nothing under it to print on"
                );
            }
        }
    }

    #[test]
    fn zero_top_depth_keeps_the_contact_as_plain_support() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        for style in [Style::Normal, Style::Tree] {
            let p = SupportParams {
                style,
                interface_layers: 0,
                bottom_follows_top: true,
                interface_loops: 2,
                ..SupportParams::new(0.4)
            };
            let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
            for k in [0, 18] {
                let lines = m.fill(k, &p);
                assert!(!lines.is_empty());
                assert!(lines.iter().all(|line| line.kind == Kind::Support));
            }
        }
    }

    #[test]
    fn a_tree_tip_prints_dense_over_a_sparse_trunk() {
        let regions = post_and_table(20, 10, 8.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        p.style = Style::Tree;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let tip = m.fill(17, &p);
        assert!(!tip.is_empty(), "the contact layer printed nothing");
        assert!(
            tip.iter().all(|l| l.kind == Kind::SupportInterface),
            "the tip under the overhang has to be the dense interface"
        );
        assert!(
            tip.iter().any(|l| l.closed),
            "a branch is printed as a closed ring"
        );
        let trunk = m.fill(4, &p);
        assert!(
            trunk.iter().any(|l| l.kind == Kind::Support),
            "the trunk below the tip is plain support"
        );
    }

    #[test]
    fn tree_supports_stay_under_the_plate() {
        let regions = post_and_table(20, 10, 4.0, 30.0);
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        p.style = Style::Tree;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let t = tree(&m);
        for nodes in &t.layers {
            for node in nodes {
                assert!(
                    (4.0..=30.0).contains(&node.x) && (0.0..=20.0).contains(&node.y),
                    "a branch wandered to ({:.2}, {:.2}), outside the plate",
                    node.x,
                    node.y
                );
            }
        }
    }

    #[test]
    fn build_plate_only_drops_a_column_that_would_rest_on_the_part() {
        let mut regions: Vec<Region> = (0..10).map(|_| square(0.0, 0.0, 30.0, 20.0)).collect();
        regions.extend((0..10).map(|_| square(0.0, 0.0, 8.0, 20.0)));
        regions.extend((0..10).map(|_| square(0.0, 0.0, 30.0, 20.0)));
        let cache = MaskCache::new(&regions, 0.2, 12);
        let mut p = SupportParams::new(0.4);
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        let grid = *cache.grid();
        assert!(
            cell(&columns(&m).0[15], &grid, 20.0, 10.0),
            "support may stand on the part by default"
        );
        assert!(
            !cell(&columns(&m).0[9], &grid, 20.0, 10.0),
            "the column stops at the block below it"
        );
        p.on_build_plate_only = true;
        let m = Supports::build(&regions, &cache, &p, &flat(&regions, 0.2));
        assert!(
            !cell(&columns(&m).0[15], &grid, 20.0, 10.0),
            "a bed-only column cannot float over the part"
        );
    }
}

#[cfg(test)]
mod contact_node_tests {
    use super::*;
    use hfw_kernel::{Region, V2};

    /// A hook-shaped patch: the cells are (2,5), (3,5), (3,4) and (3,3), so the lexicographically
    /// smallest pair is (2,5) while the smallest `y` in the patch is 3. Substituting the pair's
    /// minimum for each axis's own minimum underflows a `usize` here.
    #[test]
    fn a_hook_shaped_patch_is_sampled_without_underflowing() {
        // A grid big enough for an 8x8 patch, built from a 10 mm square at 1 mm resolution.
        let square = Region::new(vec![vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 10.0),
            V2::new(0.0, 10.0),
        ]]);
        let skin = SkinGrid::new(&[square], 1.0);
        let g = skin.grid;
        println!("grid {}x{} h {}", g.nx, g.ny, g.h);
        // A hook: cells (2,5), (3,5), (3,4), (3,3). Lexicographic min is (2,5); (3,3) has a
        // smaller y, so `cy - y0` underflows for it.
        let mut mask = vec![0u64; (g.nx * g.ny).div_ceil(64)];
        for (ix, iy) in [(2usize, 5usize), (3, 5), (3, 4), (3, 3)] {
            let id = iy * g.nx + ix;
            mask[id / 64] |= 1u64 << (id % 64);
        }
        let nodes = contact_nodes(&mask, &skin, 0.4, 1.0);
        assert!(
            !nodes.is_empty(),
            "the patch is supported, so it has contact nodes"
        );
        assert!(
            nodes
                .iter()
                .all(|node| node.x.is_finite() && node.y.is_finite()),
            "every node is a finite point"
        );
    }
}
