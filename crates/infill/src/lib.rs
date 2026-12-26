//! Skin classification and wall-clipped infill generation.
//!
//! Two things decide what a layer needs: the region that is already covered by
//! the perimeter shell, and whether a point is a top or bottom skin. Skin
//! membership is computed by intersecting the packed layer masks of the next
//! `top_layers` and the previous `bottom_layers` layers, so a solid patch only
//! appears where the model stays covered vertically.
//!
//! Masks are kept in a small ring rather than for the whole model, which keeps
//! memory flat as the layer count grows.

#![forbid(unsafe_code)]

use hfw_kernel::{Bounds, Hit, Region, SegIndex, V2};
use hfw_walls::field::{scan_inside, Grid};

use hfw_walls::{Kind, Line, WallParams};

mod bridge;
mod curves;

/// Infill pattern selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Alternating single-direction lines, 45 degrees and 135 degrees.
    Rectilinear,
    /// Both directions on every layer.
    Grid,
    /// One direction on every layer, never alternating.
    Line,
    /// Three directions sixty degrees apart, so the part resists pull in any
    /// horizontal direction rather than favouring one.
    Triangle,
    /// One direction per layer, cycling through four so consecutive layers cross.
    ///
    /// This is the flat projection of an interlocking fill: it is not Slic3r's
    /// cubic, whose strands also weave vertically within one layer's thickness.
    /// What it buys is a part that is equally strong along both horizontal axes
    /// without printing twice the plastic on any single layer.
    Cubic,
    /// Waves of the gyroid surface, phase-shifted by height.
    ///
    /// The only pattern here that is the same in every direction and the same
    /// on every layer: neighbours never line up vertically, so the part is
    /// equally stiff along all three axes, and every strand has something to
    /// land on at a shallow angle instead of nothing at all.
    Gyroid,
    /// Slices through a stack of truncated octahedra, alternating rows and
    /// columns by layer.
    Honeycomb3D,
    /// Loops inset from the sparse region's own edge, so the fill follows the
    /// part instead of a lattice drawn over it.
    Concentric,
    /// Rectilinear lines joined end to end at each scanline boundary, so the
    /// nozzle crosses to the next line instead of lifting.
    ZigZag,
    /// Two families at forty-five degrees either side of the fill angle.
    ///
    /// Geometrically this is `Pattern::Grid` turned by forty-five degrees, and it
    /// deposits the same plastic; the name is upstream's, and the direction is
    /// what a person choosing it is choosing.
    CrossHatch,
    /// A flat hexagonal lattice, drawn as the hexagons' own sides.
    ///
    /// Not `Pattern::Honeycomb3D`: that is a three-dimensional cell sliced into
    /// curves, this is a plane figure whose every bead is a straight side, so it
    /// deposits the same amount on every layer and never needs a curve fitter.
    Honeycomb,
    /// One direction on every layer, never alternated.
    Monotonic,
    /// The same geometry as `Pattern::Monotonic`, kept as its own name because
    /// the dialect spells it separately.
    MonotonicLines,
}

/// Pattern used to draw a solid surface.
///
/// These are the skin half of the dialect's fill-pattern list, restricted to the
/// ones this engine can draw. A skin is short beads inside a mask, so a pattern
/// here decides the bead direction and the order the beads run in, which is what
/// the visible face is judged on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinPattern {
    /// Direction flips between layers, so a solid block crosses itself.
    Rectilinear,
    /// One direction on every layer, each bead drawn the same way round.
    #[default]
    Monotonic,
    /// One direction on every layer, with the beads left unconnected.
    MonotonicLines,
    /// Forty-five degrees on every layer, never flipped.
    AlignedRectilinear,
    /// Loops inset from the surface edge, each one a bead wide.
    Concentric,
    /// One space-filling curve visiting every bead-sized cell of the face once.
    HilbertCurve,
    /// A single spiral, one bead wide per turn.
    ArchimedeanChords,
    /// An eight-pointed spiral, one bead wide per turn.
    OctagramSpiral,
}

/// Bridge geometry decided before any G-code is emitted.
#[derive(Clone, Copy, Debug)]
pub struct BridgeParams {
    /// Bridge line density; 1.0 makes adjacent beads touch, 0.1 is a string.
    pub density: f64,
    /// Bridge bead width in millimetres.
    pub width: f64,
    /// Forced bridge direction in degrees; `None` picks the best per layer.
    pub angle: Option<f64>,
    /// Override over sparse fill: None uses the shared angle, zero scores directions.
    pub internal_angle: Option<u8>,
    /// Longest span printed as a bridge, in millimetres; 0 means no limit.
    pub max_length: f64,
    /// Print two crossing strands across each gap before the fill lines.
    pub cross_hatch: bool,
}

impl BridgeParams {
    /// Defaults for extrusion width `w`: solid bridge lines, auto direction.
    pub fn new(w: f64) -> BridgeParams {
        BridgeParams {
            density: 1.0,
            width: w,
            angle: None,
            internal_angle: None,
            max_length: 0.0,
            cross_hatch: false,
        }
    }

    fn internal_direction(&self) -> Option<f64> {
        match self.internal_angle {
            None => self.angle,
            Some(0) => None,
            Some(deg) => Some(f64::from(deg % 180)),
        }
    }

    fn spacing(&self) -> f64 {
        self.width / self.density
    }
}

/// How far the solid shell reaches between a skin and the sparse fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalShell {
    /// Solid only where a neighbour is missing: one layer under each skin.
    Disabled,
    /// The full top/bottom window, skin footprints only.
    Partial,
    /// The full window, including the wedge under a slope.
    Enabled,
}

/// Sparse and solid infill settings.
#[derive(Clone, Copy, Debug)]
pub struct InfillParams {
    /// Sparse infill density in the range (0, 1].
    pub density: f64,
    /// Line pattern.
    pub pattern: Pattern,
    /// Solid layers below each top surface.
    pub top_layers: usize,
    /// Solid layers above each bottom surface.
    pub bottom_layers: usize,
    /// How far the solid shell reaches between the skin and the sparse fill.
    pub vertical_shell: VerticalShell,
    /// Nominal layer height, in millimetres.
    ///
    /// Only the vertical-shell band reads it: the skin the reference keeps is a
    /// number of layers thick, so turning that into a horizontal width needs the
    /// height of one. It is a property of the print, not of the infill, which is
    /// why it is easy to leave at a default and get a plausible wrong answer.
    pub layer_height: f64,
    /// Extrusion width.
    pub width: f64,
    /// Extrusion width for solid (skin) fill; zero means `width`.
    ///
    /// Adjacent skin rows overlap by the same groove the rounded beads leave
    /// half-filled, so spacing is the width less that groove rather than the
    /// width itself. PrusaSlicer and OrcaSlicer let the skin be printed with its
    /// own bead width (`solid_infill_extrusion_width`) rather than the sparse
    /// one, and overlap its rows the same way.
    pub solid_width: f64,
    /// Extrusion width for the top surface; zero means `solid_width`.
    pub top_width: f64,
    /// Pattern for the top surface.
    pub top_pattern: SkinPattern,
    /// Pattern for the bottom surface.
    pub bottom_pattern: SkinPattern,
    /// Force the interior solid every Nth layer; zero leaves it sparse.
    pub solid_every: usize,
    /// An island whose fillable area is below this prints solid, in square millimetres.
    ///
    /// 66.14 is the reference dialect's 70 mm² expressed in this engine's inset: the
    /// threshold is a *size*, and the two engines measure the area at different
    /// distances from the boundary (docs/BUGS.md, B-3; DECISION-27).
    pub solid_below_area: f64,
    /// Overlap between infill endpoints and the perimeter shell.
    pub overlap: f64,
    /// Overlap between a *solid* fill's edge and the shell, in millimetres.
    ///
    /// A negative value uses the bead groove at this layer height, so the last
    /// row laps the wall by the same overlap that neighbouring rows share. Zero
    /// clips solid rows at the shell's inner edge; positive values extend them
    /// into the wall independently of the sparse fill's overlap.
    pub skin_overlap: f64,
    /// Mask resolution used for skin classification.
    pub skin_res: f64,
    /// Sampling step used when finding where a line crosses into the shell.
    pub step: f64,
    /// Bridge line settings.
    pub bridge: BridgeParams,
    /// Longest segment tying an infill line to the perimeter, in millimetres.
    ///
    /// The dialect default is 600 percent of the infill width, which is looser
    /// than the geometric taper, so the taper stays the binding limit unless the
    /// profile tightens the anchor.
    pub anchor: f64,
    /// Ceiling on that segment, in millimetres.
    pub anchor_max: f64,
    /// Direction sparse infill prints on the first layer, in degrees.
    ///
    /// Every pattern is turned by this angle; the families that alternate by
    /// layer add 90 degrees on the odd ones, so the dialect's 45 gives the usual
    /// 45/135 cross-hatch.
    pub fill_angle: f64,
    /// Combine the sparse fill of N layers into one thicker layer; 1 is off.
    ///
    /// The engine hands this crate the intersection of the layers' free areas and
    /// the layers it replaces; the fill is then drawn on the top layer of the
    /// group at N times the spacing and N times the flow, so the plastic that two
    /// layers would have carried is laid in one pass.
    pub combine_layers: usize,
    /// Combine automatically, up to the nozzle diameter; no layer count needed.
    pub combine_auto: bool,
    /// Ceiling on a combined layer's height, in millimetres; 0 uses the nozzle.
    pub combine_max_height: f64,
}

/// One layer's share of a combined fill.
///
/// `strip` marks the cells whose sparse fill moves up to the top layer of the
/// group, and `extra` is the intersection itself, drawn at `layers` times the
/// spacing and the same multiple of the flow.
pub struct Combine<'a> {
    /// Cells this layer must not fill, because the plastic moved up.
    pub strip: &'a [u64],
    /// Cells the top layer of the group fills for the whole group.
    pub extra: &'a [u64],
    /// Number of layers the extra cells stand for.
    pub layers: usize,
}

impl InfillParams {
    /// Defaults for extrusion width `w`.
    ///
    /// Solid skin laps the shell by the bead groove, the same overlap that
    /// neighbouring rows share. The printed deck showed the cost of zero: rows
    /// stopped short of the wall and left a gap.
    pub fn new(w: f64) -> InfillParams {
        InfillParams {
            density: 0.15,
            pattern: Pattern::Rectilinear,
            top_layers: 5,
            bottom_layers: 4,
            vertical_shell: VerticalShell::Enabled,
            layer_height: 0.2,
            width: w,
            solid_width: 0.0,
            top_width: 0.0,
            top_pattern: SkinPattern::Monotonic,
            bottom_pattern: SkinPattern::Monotonic,
            solid_every: 0,
            solid_below_area: 66.14,
            overlap: 0.1 * w,
            skin_overlap: -1.0,
            skin_res: w / 4.0,
            step: w / 4.0,
            bridge: BridgeParams::new(w),
            anchor: 6.0 * w,
            anchor_max: 50.0,
            fill_angle: 45.0,
            combine_layers: 1,
            combine_auto: false,
            combine_max_height: 0.0,
        }
    }

    /// Layers above and below that count as covered when deciding solid.
    ///
    /// [`VerticalShell::Disabled`] narrows the window to the immediate
    /// neighbours, so the solid shell is one layer thick under each skin and the
    /// wedge under a slope is sparse.
    pub fn window(&self) -> (usize, usize) {
        if self.vertical_shell == VerticalShell::Disabled {
            (1, 1)
        } else {
            (self.top_layers, self.bottom_layers)
        }
    }

    /// Width of the solid-skin beads, falling back to the nominal width.
    pub fn solid_width(&self) -> f64 {
        if self.solid_width > 0.0 {
            self.solid_width
        } else {
            self.width
        }
    }

    /// Width of the top surface's beads, falling back to the solid width.
    pub fn top_solid_width(&self) -> f64 {
        if self.top_width > 0.0 {
            self.top_width
        } else {
            self.solid_width()
        }
    }

    /// The same parameters with every width-dependent number scaled to `w`.
    ///
    /// A layer printed at its own bead width needs its spacing, its skin
    /// resolution and its bridge settings moved with it, or the line search and
    /// the mask classification would still be sampling at the nominal width.
    pub fn scaled_to(&self, w: f64) -> InfillParams {
        if !(w.is_finite() && w > 0.0) || w == self.width {
            return *self;
        }
        let ratio = w / self.width;
        InfillParams {
            width: w,
            solid_width: self.solid_width * ratio,
            top_width: self.top_width * ratio,
            overlap: self.overlap * ratio,
            skin_overlap: self.skin_overlap * ratio,
            skin_res: self.skin_res * ratio,
            step: self.step * ratio,
            anchor: self.anchor * ratio,
            bridge: BridgeParams {
                width: self.bridge.width * ratio,
                ..self.bridge
            },
            ..*self
        }
    }

    /// How far an infill line may reach into the shell, in millimetres.
    ///
    /// Zero disables the anchor, which leaves each infill line ending on the
    /// inner shell boundary instead of tying into it.
    pub fn anchor_length(&self) -> f64 {
        if self.anchor <= 0.0 || self.anchor_max <= 0.0 {
            return 0.0;
        }
        self.anchor.min(self.anchor_max)
    }

    /// Radius at which the free area inside the perimeter shell begins.
    pub fn inner_offset(&self, p: &WallParams) -> f64 {
        p.thick_radius() + 0.5 * self.width - self.overlap
    }

    /// Radius at which a solid skin line may begin.
    ///
    /// The ordinary inset keeps a bead's plastic clear of the shell, which is right
    /// for sparse fill: a line that reached the wall would lay plastic over a bead
    /// already printed there. A skin is the opposite case, because it has to meet
    /// the wall it borders or the two leave a gap between them, so it is clipped
    /// where the reference slicers clip their fill: at the shell's inner edge less
    /// the overlap, one bead inside the innermost loop's path. Measured at the
    /// ordinary inset instead, a top surface narrower than twice the inset has no
    /// room for a line at all, which is what left the staircase annulus on a curved
    /// part to the perimeters.
    pub fn skin_offset(&self, p: &WallParams) -> f64 {
        let overlap = if self.skin_overlap >= 0.0 {
            self.skin_overlap
        } else {
            self.bead_overlap()
        };
        (p.thick_radius() - overlap).max(0.0)
    }

    /// The groove between two rounded beads at this layer height, in millimetres.
    ///
    /// Neighbouring walls share this overlap (see `hfw_walls::Params`), and solid
    /// skin rows do too: without it the rows only touch and a print with any flow
    /// trim leaves a groove between every pair.
    fn bead_overlap(&self) -> f64 {
        self.layer_height.max(0.0) * (1.0 - std::f64::consts::FRAC_PI_4)
    }

    /// Centre spacing of solid-skin rows of width `width`, in millimetres.
    fn solid_spacing(&self, width: f64) -> f64 {
        (width - self.bead_overlap()).max(0.5 * width)
    }

    fn sparse_spacing(&self) -> f64 {
        let families = match self.pattern {
            Pattern::Grid | Pattern::CrossHatch => 2.0,
            Pattern::Triangle => 3.0,
            _ => 1.0,
        };
        // One family: the pitch follows the bead this engine lays, which is the
        // references' thin one - see `sparse_bead`. Deriving it from the nominal width
        // put a 0.4 mm bead 2.67 mm apart where both references put a 0.357 mm bead
        // 2.38 mm apart, the same 15 % of the layer but 12 % less path, and measured +2.0 %
        // of material against their mean; with the pitch on the bead it is +0.5 %.
        //
        // Several families: the pitch stays on the nominal width and the bead carries the
        // overlap share instead. Deriving it from the thin bead as well put grid at +5.1 %,
        // so the two rules are not the same rule and the measurements say so.
        if families > 1.0 {
            families * self.width / self.density
        } else {
            self.sparse_bead() / self.density
        }
    }

    /// The bead a sparse line carries, in millimetres.
    ///
    /// Both reference slicers deposit 0.0714 mm2 of material per millimetre of sparse
    /// path - 0.357 mm on a 0.4 mm width - and they do it for every sparse pattern and at
    /// every density measured: rectilinear and grid, 15 % and 50 %. It is the sparse bead,
    /// not a property of a pattern.
    ///
    /// The 7/8 is a crossing of two families sharing their overlaps; the corner term is
    /// the correction all three slicers apply. 7/8 alone measured 0.0696 against their
    /// 0.0714, 2.6 % short, which is how the corner term was pinned.
    pub fn sparse_bead(&self) -> f64 {
        const CORNER: f64 = 1.0206;
        self.width * 0.875 * CORNER
    }

    /// Pitch of the pattern's repeating cell, in millimetres.
    ///
    /// A curved fill is anchored to a grid so that consecutive layers line up
    /// with the same lattice instead of drifting with the bounding box; the cell
    /// is the period of that lattice. `None` for the line families, which have no
    /// lattice to align to.
    ///
    /// Upstream's fills are handed the extrusion spacing, not the spacing that
    /// already accounts for density, and divide by density themselves; the same
    /// split is kept here so the cell sizes match what people have printed.
    pub fn pattern_cell(&self) -> Option<f64> {
        match self.pattern {
            Pattern::Gyroid => {
                let adjusted = (self.density * curves::GYROID_DENSITY_ADJUST).max(1e-9);
                Some(std::f64::consts::TAU * self.width / adjusted)
            }
            Pattern::Honeycomb3D => Some(2.0 * self.width / self.density.max(1e-9)),
            _ => None,
        }
    }

    /// True for patterns whose paths are curves rather than straight lines.
    pub fn is_curved(&self) -> bool {
        matches!(self.pattern, Pattern::Gyroid | Pattern::Honeycomb3D)
    }

    /// The directions this pattern prints on the layer at height index `k`.
    ///
    /// A pattern with more than one direction gives every direction its own
    /// family at `sparse_spacing()`, which already accounts for the count, so the
    /// deposited volume per layer stays tied to `density` rather than to the
    /// pattern's name.
    fn sparse_angles(&self, k: usize) -> Vec<f64> {
        let base = if k % 2 == 0 {
            self.fill_angle
        } else {
            self.fill_angle + 90.0
        };
        match self.pattern {
            Pattern::Rectilinear => vec![base],
            Pattern::Line | Pattern::Monotonic | Pattern::MonotonicLines => vec![self.fill_angle],
            Pattern::Grid => vec![self.fill_angle, self.fill_angle + 90.0],
            Pattern::CrossHatch => vec![base + 45.0, base + 135.0],
            Pattern::Triangle => vec![base, base + 60.0, base + 120.0],
            Pattern::Cubic => vec![self.fill_angle + 45.0 * (k % 4) as f64],
            Pattern::ZigZag => vec![base],
            Pattern::Gyroid | Pattern::Honeycomb3D | Pattern::Concentric | Pattern::Honeycomb => {
                Vec::new()
            }
        }
    }

    // Measured open item, kept here because this is where the next person will look:
    // both references carry a sparse bead of 0.0714 mm2 per millimetre of path on
    // *rectilinear* too, at 15 % density on a sphere - the same 0.357 mm as their grid,
    // so it is their sparse bead and not a property of any pattern. This engine runs
    // 0.0802 there, 12 % wide, and its sparse path is 9 % short at the same time: it
    // covers 418 mm2 of each layer where they cover 457 and 462, so its sparse region is
    // inset further than theirs (about 0.5 mm, from 418/457 = (1 - d/12)^2 on a 12 mm
    // radius). The two errors nearly cancel - +2.0 % of material - which is why the
    // bead alone must not be changed here: with this engine's shorter path the
    // references' bead would measure -9.2 % instead. The sparse inset is the first of
    // the two to fix, and the corpus job `sphere-0.2` records where it stands.

    /// How much of a bead a multi-direction pattern can carry, given that its lines cross.
    ///
    /// A grid is two families, and a crossing is covered by both, so laying both at full
    /// flow overfills the layer. `corpus/jobs.toml`'s stress job found it - +15.1 % on the
    /// infill class and +4.3 % on the part, against a 0.7 % miss on the same gear at
    /// rectilinear, where six fixtures had never looked.
    ///
    /// Measured, the references thin the bead and this is the constant they thin it by.
    /// The deposited material per millimetre of sparse path, read from their own G-code:
    ///
    /// | grid | 15 % density, sphere | 50 % density, gear |
    /// |---|---|---|
    /// | this engine | 0.0816 mm2/mm | 0.0816 |
    /// | OrcaSlicer | 0.0714 | 0.0714 |
    /// | PrusaSlicer | 0.0714 | 0.0714 |
    ///
    /// The same number at both densities, and the path lengths agree with this engine's to
    /// 0.3 % - so the rule is a fixed 7/8 of the nominal bead for two families, not a
    /// fraction of the crossing area. That is 0.357 mm for a 0.4 mm width. A first cut of
    /// this scaled by the overlap instead (`1 - p / 2`), which is density-dependent and
    /// therefore under-corrects wherever the pattern is sparse: it fixed the gear at 50 %
    /// and left the sphere at 15 % at +5.8 %.
    ///
    /// One family has no crossing and is left alone; three share two crossings.
    fn validate(&self) -> bool {
        self.width.is_finite()
            && self.width > 0.0
            && self.solid_width.is_finite()
            && self.solid_width >= 0.0
            && self.density >= 0.0
            && self.density <= 1.0
            && self.sparse_spacing().is_finite()
            && self.bridge.width.is_finite()
            && self.bridge.width > 0.0
            && self.bridge.spacing().is_finite()
            && self.bridge.spacing() > 0.0
            && self.skin_res.is_finite()
            && self.skin_res > 0.0
    }
}

/// Bit-packed layer mask shared by every layer of one object.
#[derive(Clone, Copy, Debug)]
pub struct SkinGrid {
    /// Sampling grid.
    pub grid: Grid,
    words: usize,
}

fn pack(mask: &[bool]) -> Vec<u64> {
    let mut out = vec![0u64; mask.len().div_ceil(64)];
    for (i, &b) in mask.iter().enumerate() {
        if b {
            out[i / 64] |= 1u64 << (i % 64);
        }
    }
    out
}

impl SkinGrid {
    /// Builds a mask grid covering `regions` at resolution `res`.
    pub fn new(regions: &[Region], res: f64) -> SkinGrid {
        Self::padded(regions, res, 0.0)
    }

    fn padded(regions: &[Region], res: f64, margin: f64) -> SkinGrid {
        let mut b = Bounds::empty();
        for r in regions {
            for ring in &r.rings {
                for &p in ring {
                    b.add(p);
                }
            }
        }
        if b.is_empty() {
            b.add(V2::ZERO);
        }
        let grid = Grid::covering(b.grown(2.0 * res + margin), res);
        SkinGrid {
            words: grid.len().div_ceil(64),
            grid,
        }
    }

    /// Packs one region into a fresh mask.
    pub fn packed(&self, region: &Region) -> Vec<u64> {
        if region.rings.is_empty() {
            vec![0u64; self.words]
        } else {
            pack(&scan_inside(region, &self.grid))
        }
    }

    /// Tests one point against a packed mask.
    pub fn is_set(&self, bits: &[u64], p: V2) -> bool {
        self.cell(p)
            .is_some_and(|id| (bits[id / 64] >> (id % 64)) & 1 == 1)
    }

    fn cell(&self, p: V2) -> Option<usize> {
        let ix = ((p.x - self.grid.origin.x) / self.grid.h).round();
        let iy = ((p.y - self.grid.origin.y) / self.grid.h).round();
        if ix < 0.0 || iy < 0.0 || ix >= self.grid.nx as f64 || iy >= self.grid.ny as f64 {
            return None;
        }
        Some(self.grid.id(ix as usize, iy as usize))
    }
}

/// Packed layer masks used for skin classification.
///
/// The masks are built when the cache is created, over a closed range of
/// layers, and never change afterwards. That is what lets the caller classify
/// several layers at once from different threads: reading a mask takes `&self`,
/// so the same cache can be shared, where a lazily filled one could not.
///
/// The range has to cover every layer the reader asks about, which means the
/// layers just below the first one read and just above the last, as far as the
/// deepest skin window reaches.
/// Area two boxes share; zero when they do not touch.
fn overlap_area(a: &Bounds, b: &Bounds) -> f64 {
    let w = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
    let h = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
    if w <= 0.0 || h <= 0.0 {
        0.0
    } else {
        w * h
    }
}

/// The region's separate bodies: one per outermost ring, each with its own holes.
///
/// A plate plans more than one object on a layer, so `Region::area` and
/// `Region::perimeter` describe the *plate*, not a part. The vertical shell's band is a
/// property of one body — how much that object's own cross-section receded over its own
/// perimeter — and reading it from the layer let an island shrinking beside a cube give
/// the cube a band it had not earned (docs/BUGS.md, "a plate is not the sum of its
/// objects"). The small-island threshold already worked per body; it can use this too.
fn bodies(region: &Region) -> Vec<Region> {
    // A slice contour can arrive empty — a layer that grazed the plane leaves one — and an
    // empty ring has no point to probe with. Dropping them keeps the probe below from
    // indexing nothing, which is what a real model does on its first layer (the Benchy did).
    let rings: Vec<&Vec<V2>> = region
        .rings
        .iter()
        // Three points is the least that bounds an area, and a contour below that is a
        // graze rather than a body: offsetting one is what makes the boolean library assert
        // on a degenerate unit vector (the Benchy did, from a planning slice worker).
        .filter(|ring| ring.len() >= 3)
        .collect();
    let n = rings.len();
    if n == 0 {
        return Vec::new();
    }
    let areas: Vec<f64> = rings
        .iter()
        .map(|ring| hfw_kernel::ring_signed_area(ring).abs())
        .collect();
    let mut depth = vec![0usize; n];
    let mut parent = vec![usize::MAX; n];
    for i in 0..n {
        let probe = rings[i][0];
        for j in 0..n {
            if i == j || !hfw_kernel::ring_contains(rings[j], probe) {
                continue;
            }
            depth[i] += 1;
            if parent[i] == usize::MAX || areas[j] < areas[parent[i]] {
                parent[i] = j;
            }
        }
    }
    let mut out = Vec::new();
    for i in 0..n {
        if depth[i] % 2 != 0 {
            continue;
        }
        let mut body: Vec<Vec<V2>> = vec![rings[i].clone()];
        for hole in 0..n {
            if depth[hole] % 2 == 1 && parent[hole] == i {
                body.push(rings[hole].clone());
            }
        }
        out.push(Region::new(body));
    }
    out
}

/// A layer stack's masks: coverage, air, and the bands derived from them.
///
/// The range has to cover every layer the reader asks about, which means the
/// layers just below the first one read and just above the last, as far as the
/// deepest skin window reaches.
pub struct MaskCache<'a> {
    regions: &'a [Region],
    grid: SkinGrid,
    lo: usize,
    masks: Vec<Vec<u64>>,
}

impl<'a> MaskCache<'a> {
    /// Masks for every layer.
    ///
    /// `capacity` is kept for the callers that sized it, but nothing is evicted:
    /// the whole stack has to be in hand for the layers to be classified in
    /// parallel.
    pub fn new(regions: &'a [Region], res: f64, capacity: usize) -> MaskCache<'a> {
        let hi = regions.len().saturating_sub(1);
        let _ = capacity;
        MaskCache::window(regions, res, 0, hi)
    }

    /// Masks for layers `lo..=hi`.
    pub fn window(regions: &'a [Region], res: f64, lo: usize, hi: usize) -> MaskCache<'a> {
        Self::on_grid(regions, SkinGrid::new(regions, res), lo, hi)
    }

    /// Rebuild this mask window with extra room around the model for support.
    pub fn padded(&self, margin: f64) -> MaskCache<'a> {
        let grid = SkinGrid::padded(self.regions, self.grid.grid.h, margin);
        Self::on_grid(self.regions, grid, self.lo, self.lo + self.masks.len() - 1)
    }

    fn on_grid(regions: &'a [Region], grid: SkinGrid, lo: usize, hi: usize) -> MaskCache<'a> {
        let hi = hi.min(regions.len().saturating_sub(1));
        let lo = lo.min(hi);
        let masks = (lo..=hi).map(|k| grid.packed(&regions[k])).collect();
        MaskCache {
            regions,
            grid,
            lo,
            masks,
        }
    }

    /// The shared mask grid.
    pub fn grid(&self) -> &SkinGrid {
        &self.grid
    }

    /// Word count of one packed layer mask.
    pub fn words(&self) -> usize {
        self.grid.words
    }

    /// First layer this cache holds a mask for.
    pub fn first_layer(&self) -> usize {
        self.lo
    }

    /// Packed mask of layer `k` exactly as the slicer produced it.
    pub fn own_bits(&self, k: usize) -> Vec<u64> {
        self.bits(k).to_vec()
    }

    /// Number of masks currently held.
    pub fn resident(&self) -> usize {
        self.masks.len()
    }

    fn bits(&self, k: usize) -> &[u64] {
        match k.checked_sub(self.lo).and_then(|i| self.masks.get(i)) {
            Some(bits) => bits,
            None => {
                debug_assert!(false, "layer {k} is outside the mask window");
                &[]
            }
        }
    }

    /// Bits of layer `k - 1`, empty on the first layer.
    ///
    /// This is the anchor mask: a bridge line is only a bridge when its ends
    /// land on material that the previous layer actually printed.
    pub fn below_bits(&self, k: usize) -> Vec<u64> {
        if k == 0 {
            return vec![0u64; self.grid.words];
        }
        self.bits(k - 1).to_vec()
    }

    /// Bits of layer `k` with nothing printed underneath them.
    ///
    /// These are the cells a bridge has to span. The first layer is exempt
    /// because the bed supports it.
    pub fn air_below_bits(&self, k: usize) -> Vec<u64> {
        let own = self.bits(k).to_vec();
        if k == 0 {
            return vec![0u64; own.len()];
        }
        let below = self.bits(k - 1).to_vec();
        own.iter().zip(&below).map(|(o, b)| o & !b).collect()
    }

    /// Bits of layer `k-1` that will actually be printed as **sparse fill**.
    ///
    /// This is the internal-bridge condition and it is the layer below's own
    /// classification, not a question about this layer. A layer can be printed solid
    /// for its own reasons — every `solid_every`th one, an island under the area
    /// threshold, a `vertical_shell` band, or a span over air — and a layer resting on
    /// *any* of those is not bridging over sparse fill. Measuring the layer below in the
    /// G-code is what separates the cube's layer 95 (sparse under it, bridged by both
    /// references) from `overhang_span`'s underside and the torus's shell band (solid
    /// under it, printed as plain solid by both), which depth alone does not
    /// (`docs/BUGS.md` B-5 and B-7).
    pub fn sparse_below_bits(&self, k: usize, ip: &InfillParams, p: &WallParams) -> Vec<u64> {
        if k == 0 {
            return vec![0u64; self.grid.words];
        }
        let below = k - 1;
        // A layer printed solid from edge to edge supports anything on top of it.
        if ip.solid_every > 0 && below % ip.solid_every == 0 {
            return vec![0u64; self.grid.words];
        }
        // The same mask the fill itself uses, `vertical_shell` included: the shell
        // band is printed solid, so the layer above it is not bridging over sparse
        // fill. Asking `solid_bits` alone missed it and left the torus's four bands
        // tagged (docs/BUGS.md, B-7).
        let solid = self.solid_bits_for(below, ip, ip.skin_offset(p));
        // **This layer's** cells that the layer below does not print solid under. Masking with
        // layer k-1 instead - which is what this did until 2026-12-08 - drops every cell that has
        // *nothing* below it, because a cell with nothing there is absent from `bits(k-1)` rather
        // than "not solid": measured on bridge30's plate, the first layer over a 30 mm gap reported
        // 4 598 unsupported cells where the gap is 30 000, and the layer *above* the gap reported
        // 8 000. The classifier then bridged the three layers resting on the plate and refused the
        // one over the air (docs/BUGS.md, B-4).
        // A cell on the layer below with nothing underneath it was printed solid too: a
        // span over air is a bridge (nozzle-tall) and a cantilever's underside is plain
        // solid fill, and neither is sparse support. Without this the layer *above* a
        // bridge re-tags as an internal bridge - bridge30's 16.4-16.8 and
        // overhang_span's slab bottom - where both references print solid infill
        // (same measurement, same section).
        let over_air_below = self.air_below_bits(below);
        let mut out: Vec<u64> = self
            .bits(k)
            .iter()
            .zip(solid.iter().zip(&over_air_below))
            .map(|(own, (s, a))| own & !(s | a))
            .collect();
        // Islands under the area threshold are solid too, and they are solid on
        // every layer they appear on.
        if ip.solid_below_area > 0.0 && ip.density > 0.0 {
            // The question is what the layer *below* has there, so the island footprint is that
            // layer's, in the same cell space. Taking this layer's instead let the island's own
            // outline through on the first layer above it, where the island has already ended.
            let inset = inset_region(&self.regions[below], ip.inner_offset(p));
            if let Some(small) = small_island_bits(&inset, &self.grid, ip.solid_below_area) {
                for (word, bits) in out.iter_mut().zip(&small) {
                    *word &= !*bits;
                }
            }
        }
        out
    }

    /// Bits of layer `k` whose fill is sparse: inside the outline, not solid
    /// skin, and not bridging over air.
    ///
    /// Combined infill moves the intersection of these across a group of
    /// layers, so the answer has to be the same classification the fill itself
    /// uses; anything else and a combined layer would either print twice or
    /// leave a hole.
    pub fn sparse_own_bits(&self, k: usize, top: usize, bottom: usize) -> Vec<u64> {
        let solid = self.solid_bits(k, top, bottom);
        let air = self.air_below_bits(k);
        let own = self.own_bits(k);
        own.iter()
            .zip(solid.iter().zip(&air))
            .map(|(o, (s, a))| o & !((s & !a) | a))
            .collect()
    }

    /// Bits of layer `k` that form the visible top surface.
    ///
    /// A cell is visible when layer `k` covers it and the layer directly above
    /// does not. That is stricter than the skin rule on purpose: skin is solid
    /// for several layers so the surface has something underneath, but only the
    /// outermost one is the surface a nozzle can actually flatten.
    pub fn top_bits(&self, k: usize) -> Vec<u64> {
        let own = self.bits(k).to_vec();
        if k + 1 >= self.regions.len() {
            return own;
        }
        let above = self.bits(k + 1).to_vec();
        own.iter().zip(&above).map(|(o, a)| o & !a).collect()
    }

    /// Bits of layer `k` that are solid because they sit within `top` layers
    /// of the surface above.
    ///
    /// This is the top-surface half of [`MaskCache::solid_bits`]: the same
    /// coverage test, with the bottom condition dropped. A line inside these
    /// cells is the face the print is judged on, so the writer gives it the
    /// top-surface speed and acceleration when a profile sets them.
    pub fn top_skin_bits(&self, k: usize, top: usize) -> Vec<u64> {
        let words = self.grid.words;
        let real_top = top.min(self.regions.len() - 1 - k);
        let mut cov = vec![u64::MAX; words];
        for j in 1..=real_top {
            let bits = self.bits(k + j);
            for (c, b) in cov.iter_mut().zip(bits) {
                *c &= *b;
            }
        }
        if real_top < top {
            cov.iter_mut().for_each(|w| *w = 0);
        }
        let own = self.bits(k).to_vec();
        own.iter().zip(&cov).map(|(o, c)| o & !c).collect()
    }

    /// Bits marking the part of layer `k` that is neither top nor bottom skin.
    ///
    /// Horizontal width, in millimetres, of the solid band the reference's
    /// `ensure_vertical_shell_thickness = enabled` lays inside the boundary.
    ///
    /// PrusaSlicer keeps a skin `n` layers thick *measured perpendicular to the
    /// surface*. On a layer whose boundary recedes `s` millimetres sideways per
    /// millimetre of height that is a horizontal band `n * lh * s` wide, laid as
    /// whole beads and dropped entirely when it would be less than one bead
    /// (`docs/BUGS.md`, "measured, rule recovered": on a sphere the reference
    /// lays 2 beads at z=4, 1 at z=8, none from z=10 to 19, 5 at z=28.8).
    ///
    /// The recession is read off the areas of the layers in the window — an area
    /// difference over a perimeter is a mean sideways step, exact for a boundary
    /// Solid mask with the vertical-shell band added on both sides, per body.
    ///
    /// The band is the layer minus its own inward offset, so it is a ring just
    /// inside the boundary — which is what the reference emits, and is why the
    /// column test alone never finds it: that band is only `recession` wide, and
    /// the perimeters have already covered it.
    /// `start` is how far the ring sits inside the part's boundary — the inner
    /// edge of the perimeter shell, because a band measured from the boundary
    /// itself lies entirely under the walls and is culled a few lines later. The
    /// reference puts its first ring 1.0 mm inside a 13.0 mm boundary, which is
    /// where `start` comes from.
    ///
    /// Every number here is a property of one **body**, not of the layer: an object's
    /// band is its own cross-section's recession over its own perimeter. Read from the
    /// merged layer, an island shrinking beside a cube changed the cube's band.
    pub fn solid_bits_shell(
        &self,
        k: usize,
        top: usize,
        bottom: usize,
        lh: f64,
        w: f64,
        start: f64,
    ) -> Vec<u64> {
        let mut solid = self.solid_bits(k, top, bottom);
        let start = start.max(0.0);
        let tol = |d: f64| (0.25 * d).max(0.05);
        for body in bodies(&self.regions[k]) {
            let band = self.band_for(k, &body, top, bottom, lh, w);
            if band <= 0.0 {
                continue;
            }
            // A body narrower than twice the ring it would carry has no ring to give, and
            // asking the boolean for one is the other way a degenerate segment gets in.
            let b = body.bounds();
            let reach = 2.0 * (start + band);
            if b.max.x - b.min.x <= reach || b.max.y - b.min.y <= reach {
                continue;
            }
            let outer = if start > 0.0 {
                self.grid
                    .packed(&hfw_walls::offset_region(&body, -start, tol(start)))
            } else {
                self.grid.packed(&body)
            };
            let inner = self.grid.packed(&hfw_walls::offset_region(
                &body,
                -(start + band),
                tol(start + band + 1e-9),
            ));
            for (i, c) in inner.iter().enumerate() {
                solid[i] |= outer[i] & !*c;
            }
        }
        solid
    }

    /// How wide a shell band one body earns, from its own recession.
    fn band_for(&self, k: usize, body: &Region, top: usize, bottom: usize, lh: f64, w: f64) -> f64 {
        let sane = |v: f64| v.is_finite() && v > 0.0;
        if !sane(lh) || !sane(w) {
            return 0.0;
        }
        let perimeter = body.perimeter();
        if !sane(perimeter) {
            return 0.0;
        }
        let here = body.area();
        let bounds = body.bounds();
        let mut band: f64 = 0.0;
        // Each side keeps its own window: the reference fills one layer shallower
        // on the top side of a sphere than on the bottom, which is 5 against 4.
        for (up, n) in [(true, top), (false, bottom)] {
            let room = if up { self.regions.len() - 1 - k } else { k };
            let j = n.min(room);
            if j == 0 {
                continue;
            }
            // A body has a recession on this side only if it *continues* there: the
            // adjacent layer must hold a comparable body in the same place. A plate that
            // starts on top of two support legs has no predecessor - matching its 56x20
            // box against a leg 8x20 read it as having receded by 86 % and laid a 4.8 mm
            // shell band round the whole plate on overhang_span's z = 12.2..12.8
            // (docs/BUGS.md, B-9). The same body shares at least half of the larger of the
            // two cross-sections; a leg under a plate shares a seventh of it.
            let adjacent = if up {
                &self.regions[k + 1]
            } else {
                &self.regions[k - 1]
            };
            let same_body = |there: &Region| {
                bodies(there)
                    .into_iter()
                    .filter_map(|candidate| {
                        let shared = overlap_area(&candidate.bounds(), &bounds);
                        (shared >= 0.5 * candidate.area().max(here)).then_some((shared, candidate))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, body)| body)
            };
            let Some(near) = same_body(adjacent) else {
                continue;
            };
            // The body itself at the window's far layer: it has to line up with the one on
            // the adjacent layer, not merely with this one, or a leg two layers under a
            // plate would still be read as the plate's own recession.
            let there = if up {
                &self.regions[k + j]
            } else {
                &self.regions[k - j]
            };
            let near_bounds = near.bounds();
            let other = bodies(there)
                .into_iter()
                .filter_map(|candidate| {
                    let lined_up = overlap_area(&candidate.bounds(), &near_bounds);
                    let area = candidate.area();
                    (lined_up >= 0.5 * area.max(near.area())).then_some((area, candidate))
                })
                .max_by(|a, b| {
                    overlap_area(&a.1.bounds(), &bounds)
                        .total_cmp(&overlap_area(&b.1.bounds(), &bounds))
                })
                .map(|(area, _)| area);
            let Some(other) = other else {
                continue;
            };
            let recession = (other - here).abs() / perimeter;
            // The reference lays a band one nominal bead wide as soon as the ring it
            // would need is within about a quarter of a bead of one, and lays nothing
            // below that: it does not print a ring narrower than a bead, but neither
            // does it skip one that would leave a sliver. Measured on cones (a constant
            // slope, so the band is exactly `slope x window`), by laying cones whose
            // band differs by 0.01 mm and reading which layers carry OrcaSlicer's
            // "Internal solid infill" ring: at 0.40 mm of width a band of 0.30 lays
            // nothing and 0.31 lays one; at 0.50, 0.39 nothing and 0.40 one; at 0.60,
            // 0.46 nothing and 0.50 one. So the threshold is 0.77 of the width, which
            // is where `floor(recession / width)` is still zero and the band below
            // the old rule used to be dropped (docs/BUGS.md, the skin entry).
            let beads = (recession / w).floor().max(0.0);
            if recession >= 0.77 * w {
                band = band.max(beads.max(1.0) * w);
            }
        }
        band
    }

    /// Solid mask for a layer under the params' vertical-shell setting.
    pub fn solid_bits_for(&self, k: usize, ip: &InfillParams, start: f64) -> Vec<u64> {
        let (top, bottom) = ip.window();
        match ip.vertical_shell {
            VerticalShell::Enabled => {
                self.solid_bits_shell(k, top, bottom, ip.layer_height, ip.width, start)
            }
            VerticalShell::Partial | VerticalShell::Disabled => self.solid_bits(k, top, bottom),
        }
    }

    /// Just the vertical-shell band of layer `k`, without the top and bottom skin.
    ///
    /// The band is a ring one or more beads wide just inside the perimeter shell. It is
    /// filled along the ring (concentric) rather than across it: a rectilinear family
    /// crossing a one-bead annulus leaves the curved end gap of every chord unprinted,
    /// which measured 9-18 % of the ring on a sphere (`docs/BUGS.md`, the skin entry).
    /// Empty unless `ensure_vertical_shell_thickness` is `enabled`.
    pub fn shell_bits(&self, k: usize, ip: &InfillParams, start: f64) -> Vec<u64> {
        let none = vec![0u64; self.grid.words];
        if ip.vertical_shell != VerticalShell::Enabled {
            return none;
        }
        let (top, bottom) = ip.window();
        let all = self.solid_bits_shell(k, top, bottom, ip.layer_height, ip.width, start);
        let skin = self.solid_bits(k, top, bottom);
        all.iter().zip(&skin).map(|(a, s)| a & !*s).collect()
    }

    /// The vertical-shell band as loops that run along it, clipped to the band's cells.
    ///
    /// The band is a ring `n` beads wide just inside the perimeter shell, so it holds `n`
    /// loops at `start + (i + 1/2) * width`. Filling it with the layer's skin pattern
    /// instead (a rectilinear family crossing the ring) loses the curved end gap of every
    /// chord: measured on a sphere, 9-18 % of the ring, which was most of the skin class's
    /// deficit (`docs/BUGS.md`, the skin entry). Each loop is split wherever it leaves the
    /// band's own cell mask, so a layer where the band overlaps top or bottom skin prints
    /// those arcs once, by the skin pattern.
    pub fn shell_lines(&self, k: usize, ip: &InfillParams, start: f64, width: f64) -> Vec<Line> {
        let shell = self.shell_bits(k, ip, start);
        if shell.iter().all(|word| *word == 0) {
            return Vec::new();
        }
        let (top, bottom) = ip.window();
        let grid = &self.grid;
        let tol = |d: f64| (0.25 * d).max(0.05);
        let mut out = Vec::new();
        for body in bodies(&self.regions[k]) {
            let band = self.band_for(k, &body, top, bottom, ip.layer_height, ip.width);
            if band <= 0.0 {
                continue;
            }
            let spacing = ip.width;
            let loops = (band / spacing).round().max(1.0) as usize;
            // A band loop is the only bead across its strip, so it has no solid
            // neighbour to share the rounded corners with; carry the full rectangle.
            let groove = ip.bead_overlap();
            let flow = if width > groove {
                width / (width - groove)
            } else {
                1.0
            };
            for i in 0..loops {
                let d = start + (i as f64 + 0.5) * spacing;
                let ring = hfw_walls::offset_region(&body, -d, tol(d));
                for pts in &ring.rings {
                    let mut run: Vec<V2> = Vec::new();
                    for pair in pts.windows(2) {
                        let mid = (pair[0] + pair[1]) * 0.5;
                        if grid.is_set(&shell, mid) {
                            if run.is_empty() {
                                run.push(pair[0]);
                            }
                            run.push(pair[1]);
                        } else if run.len() >= 2 {
                            out.push(shell_line(std::mem::take(&mut run), width, flow));
                        } else {
                            run.clear();
                        }
                    }
                    // Close the run across the seam if both ends are in the band.
                    if run.len() >= 2 && grid.is_set(&shell, (run[0] + run[run.len() - 1]) * 0.5) {
                        run.push(run[0]);
                    }
                    if run.len() >= 2 {
                        out.push(shell_line(run, width, flow));
                    }
                }
            }
        }
        out
    }

    /// Bits marking the part of layer `k` that is neither top nor bottom skin.
    ///
    /// A cell stays sparse only while it remains covered `top` layers above and
    /// `bottom` layers below; anything else becomes solid.
    pub fn solid_bits(&self, k: usize, top: usize, bottom: usize) -> Vec<u64> {
        let words = self.grid.words;
        let real_top = top.min(self.regions.len() - 1 - k);
        let real_bottom = bottom.min(k);
        let mut cov_top = vec![u64::MAX; words];
        for j in 1..=real_top {
            let bits = self.bits(k + j);
            for (c, b) in cov_top.iter_mut().zip(bits) {
                *c &= *b;
            }
        }
        if real_top < top {
            cov_top.iter_mut().for_each(|w| *w = 0);
        }
        let mut cov_bot = vec![u64::MAX; words];
        for j in 1..=real_bottom {
            let bits = self.bits(k - j);
            for (c, b) in cov_bot.iter_mut().zip(bits) {
                *c &= *b;
            }
        }
        if real_bottom < bottom {
            cov_bot.iter_mut().for_each(|w| *w = 0);
        }
        let own = self.bits(k);
        (0..words)
            .map(|i| own[i] & !(cov_top[i] & cov_bot[i]))
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Ctx<'a> {
    region: &'a Region,
    inset: &'a Region,
    inset_solid: &'a Region,
    index: &'a SegIndex,
    grid: &'a SkinGrid,
    mask: &'a [u64],
    thr: f64,
    ip: &'a InfillParams,
    all_solid: bool,
    width: f64,
    anchor: f64,
}

fn family(cx: &Ctx, theta: f64, spacing: f64, want_solid: bool) -> Vec<Line> {
    let u = V2::new(theta.cos(), theta.sin());
    let n = V2::new(-u.y, u.x);
    let (mut cmin, mut cmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in &cx.region.rings {
        for &p in ring {
            let c = n.dot(p);
            cmin = cmin.min(c);
            cmax = cmax.max(c);
        }
    }
    if !(spacing.is_finite() && spacing > 0.0) {
        return Vec::new();
    }
    let i0 = (cmin / spacing).ceil() as i64;
    let i1 = (cmax / spacing).floor() as i64;
    let min_len = cx.width;
    let span_rings = if want_solid {
        &cx.inset_solid.rings
    } else {
        &cx.inset.rings
    };
    let kind = if want_solid {
        Kind::Solid
    } else {
        Kind::Infill
    };
    let mut out = Vec::new();
    for i in i0..=i1 {
        let c = (i as f64 + 1e-7) * spacing;
        let mut ts: Vec<f64> = Vec::new();
        for ring in span_rings {
            let m = ring.len();
            for k in 0..m {
                let a = ring[k];
                let b = ring[(k + 1) % m];
                let ca = n.dot(a);
                let cb = n.dot(b);
                if (ca <= c) != (cb <= c) {
                    let f = (c - ca) / (cb - ca);
                    ts.push(u.dot(a + (b - a) * f));
                }
            }
        }
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let valid = |t: f64| -> bool {
            if cx.all_solid {
                return want_solid;
            }
            let p = n * c + u * t;
            cx.grid.is_set(cx.mask, p) == want_solid
        };
        for pair in ts.chunks(2) {
            if pair.len() != 2 {
                continue;
            }
            let (t0, t1) = (pair[0], pair[1]);
            if t1 - t0 < min_len {
                continue;
            }
            let nsteps = (((t1 - t0) / cx.ip.step).ceil() as usize).max(1);
            let ext = |t: f64| -> f64 {
                if cx.anchor <= 0.0 {
                    return 0.0;
                }
                let p = n * c + u * t;
                match cx.index.nearest(p, cx.thr + 1e-3) {
                    Some(hit) => {
                        let nb = (p - hit.foot).norm();
                        let cs = u.dot(nb).abs().max(0.2);
                        let tn = (1.0 - cs * cs).max(0.0).sqrt() / cs;
                        // Half a bead is the bead's own half-width: the anchor closes the
                        // corner between an oblique line and the shell, and more than that
                        // is plastic laid across the wall (docs/BUGS.md B-10).
                        (0.5 * cx.width * tn).min(0.5 * cx.width).min(cx.anchor)
                    }
                    None => 0.0,
                }
            };
            let emit = |a: f64, b: f64, out: &mut Vec<Line>| {
                if b - a >= min_len {
                    let (a, b) = (a - ext(a), b + ext(b));
                    out.push(Line {
                        pts: vec![n * c + u * a, n * c + u * b],
                        width: vec![cx.width; 2],
                        closed: false,
                        kind,
                        overhang: 0.0,
                        object: 0,
                        flow: 1.0,
                    });
                }
            };
            let mut prev_t = t0;
            let mut prev_v = valid(t0);
            let mut start = if prev_v { Some(t0) } else { None };
            for j in 1..=nsteps {
                let t = t0 + (t1 - t0) * j as f64 / nsteps as f64;
                let v = valid(t);
                if v != prev_v {
                    let (mut lo, mut hi) = (prev_t, t);
                    for _ in 0..26 {
                        let mid = 0.5 * (lo + hi);
                        if valid(mid) == prev_v {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let tb = 0.5 * (lo + hi);
                    if prev_v {
                        if let Some(s) = start {
                            emit(s, tb, &mut out);
                        }
                        start = None;
                    } else {
                        start = Some(tb);
                    }
                }
                prev_v = v;
                prev_t = t;
            }
            if prev_v {
                if let Some(s) = start {
                    emit(s, t1, &mut out);
                }
            }
        }
    }
    out
}

/// One corner of a flat-topped hexagon, at sixty-degree steps.
fn hex_corner(centre: V2, side: f64, k: usize) -> V2 {
    let angle = std::f64::consts::FRAC_PI_3 * k as f64;
    centre + V2::new(side * angle.cos(), side * angle.sin())
}

fn straight(a: V2, b: V2, width: f64, kind: Kind) -> Line {
    Line {
        pts: vec![a, b],
        width: vec![width; 2],
        closed: false,
        kind,
        overhang: 0.0,
        object: 0,
        flow: 1.0,
    }
}

/// A flat hexagonal lattice, drawn as the hexagons' own sides.
///
/// Every side is shared by two cells, so the bead length per unit area is
/// `1 / (side * sqrt(3) / 2)`; setting that equal to the density over the bead
/// width gives the side length below, which is upstream's own relation. Cells are
/// laid out on a flat-topped lattice and each side is clipped to the fill mask, so
/// a hexagon straddling the region's edge contributes the part of itself that is
/// inside rather than nothing.
fn honeycomb_fill(cx: &Ctx, spacing: f64) -> Vec<Line> {
    let side = 2.0 / 3.0f64.sqrt() * spacing;
    let rb = cx.region.bounds();
    let (dx, dy) = (1.5 * side, 3.0f64.sqrt() * side);
    let i0 = ((rb.min.x - 2.0 * side) / dx).floor() as i64;
    let i1 = ((rb.max.x + 2.0 * side) / dx).ceil() as i64;
    let j0 = ((rb.min.y - 2.0 * side) / dy).floor() as i64;
    let j1 = ((rb.max.y + 2.0 * side) / dy).ceil() as i64;
    let mut out = Vec::new();
    let mut drawn: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    for i in i0..=i1 {
        for j in j0..=j1 {
            let centre = V2::new(i as f64 * dx, (j as f64 + 0.5 * (i & 1) as f64) * dy);
            let mut previous = hex_corner(centre, side, 5);
            for corner in 0..6 {
                let next = hex_corner(centre, side, corner);
                let mid = (previous + next) * 0.5;
                let key = (
                    (mid.x * 1000.0).round() as i64,
                    (mid.y * 1000.0).round() as i64,
                );
                if drawn.insert(key) {
                    side_spans(cx, previous, next, &mut out);
                }
                previous = next;
            }
        }
    }
    out
}

/// Emits the part of one straight side that lies inside the fill mask.
///
/// A side wholly inside is one bead and costs three point tests; only a side that
/// crosses the boundary is sampled, because a lattice over a 200 mm plate has
/// thousands of sides and each sampled side is thirty lookups.
fn side_spans(cx: &Ctx, a: V2, b: V2, out: &mut Vec<Line>) {
    let inside = |p: V2| cx.grid.is_set(cx.mask, p) && cx.index.nearest(p, cx.thr).is_none();
    if inside(a) && inside(b) && inside((a + b) * 0.5) {
        out.push(straight(a, b, cx.width, Kind::Infill));
        return;
    }
    let length = a.dist(b);
    if length <= 0.0 {
        return;
    }
    let at = |t: f64| a + (b - a) * t;
    let steps = ((length / cx.ip.step).ceil() as usize).max(1);
    let mut start = inside(a).then_some(0.0);
    let mut previous = 0.0;
    let mut previous_inside = start.is_some();
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let here = inside(at(t));
        if here != previous_inside {
            let (mut lo, mut hi) = (previous, t);
            for _ in 0..18 {
                let mid = 0.5 * (lo + hi);
                if inside(at(mid)) == previous_inside {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let edge = 0.5 * (lo + hi);
            if previous_inside {
                if let Some(s) = start.take() {
                    if (edge - s) * length >= cx.width {
                        out.push(straight(at(s), at(edge), cx.width, Kind::Infill));
                    }
                }
            } else {
                start = Some(edge);
            }
        }
        previous = t;
        previous_inside = here;
    }
    if let Some(s) = start {
        if (1.0 - s) * length >= cx.width {
            out.push(straight(at(s), b, cx.width, Kind::Infill));
        }
    }
}

/// Joins a family's lines end to end, so a zig-zag is one path per run.
///
/// The connector is tested against the mask before it is drawn: two spans of one
/// scanline can be separated by a hole, and joining those would lay a bead across
/// it. This is also why a zig-zag skips the shell walk — the join *is* the
/// connection, and doing both would walk the wall and then cross the part.
fn link_zigzag(lines: Vec<Line>, cx: &Ctx, max_gap: f64, anchor: f64) -> Vec<Line> {
    let inside = |p: V2| cx.grid.is_set(cx.mask, p) && cx.index.nearest(p, cx.thr).is_none();
    let mut out = Vec::new();
    let mut run: Option<Line> = None;
    for line in lines {
        let Some(mut joined) = run.take() else {
            run = Some(line);
            continue;
        };
        let end = *joined.pts.last().unwrap();
        let (to_first, to_last) = (end.dist(line.pts[0]), end.dist(*line.pts.last().unwrap()));
        if to_first.min(to_last) > max_gap {
            out.push(joined);
            run = Some(line);
            continue;
        }
        let mut pts = line.pts.clone();
        if to_last < to_first {
            pts.reverse();
        }
        if !inside((end + pts[0]) * 0.5) {
            out.push(joined);
            run = Some(line);
            continue;
        }
        joined.pts.append(&mut pts);
        let n = joined.pts.len();
        joined.width = vec![joined.width[0]; n];
        run = Some(joined);
    }
    if let Some(joined) = run {
        out.push(joined);
    }
    if anchor > 0.0 {
        for run in &mut out {
            let first = run.pts[0];
            if let Some(&second) = run.pts.get(1) {
                if first.dist(second) > 1e-9 {
                    run.pts[0] = first + (first - second).norm() * anchor;
                }
            }
            let n = run.pts.len();
            let last = run.pts[n - 1];
            if n >= 2 && last.dist(run.pts[n - 2]) > 1e-9 {
                run.pts[n - 1] = last + (last - run.pts[n - 2]).norm() * anchor;
            }
        }
    }
    out
}

/// Where each boundary segment sits: which ring, and the vertex it starts at.
///
/// A segment index from `SegIndex` is an index into `Region::segments()`, which
/// walks the rings in order, so this is the map back to the ring geometry.
struct RingMap {
    at: Vec<(usize, usize)>,
}

impl RingMap {
    fn new(rings: &[Vec<V2>]) -> RingMap {
        let mut at = Vec::new();
        for (r, ring) in rings.iter().enumerate() {
            for i in 0..ring.len() {
                at.push((r, i));
            }
        }
        RingMap { at }
    }
}

/// The boundary a connect bead walks, and the index that finds it.
///
/// The walk has to happen on the *inner* edge of the wall band, not on the part
/// outline: a bead laid on the outline is a second pass over the outermost wall,
/// which is the face the print is judged on. `thr` is the same inward offset the
/// sparse mask is drawn from, so the walk sits exactly where the infill stops.
struct Walk {
    rings: Vec<Vec<V2>>,
    map: RingMap,
    index: SegIndex,
}

fn anchor_walk(region: &Region, thr: f64, ip: &InfillParams) -> Option<Walk> {
    if ip.anchor <= 0.0 || ip.anchor_max <= 0.0 || thr <= 0.0 || region.rings.is_empty() {
        return None;
    }
    let index = SegIndex::new(
        region.segments(),
        region.bounds().grown(2.0 * thr),
        (0.5 * thr).max(0.3),
    );
    Some(Walk {
        map: RingMap::new(&region.rings),
        rings: region.rings.clone(),
        index,
    })
}

/// The area inside the wall band: what the sparse fill is drawn on.
///
/// This is the region `solid_infill_below_area` is measured against. Upstream
/// applies that threshold to its fill surfaces, which are the layer's area after
/// the perimeters come off, not to the part outline: an arm 3 mm wide and 30 mm
/// long is a 1500 mm² outline but a 36 mm² infill strip, and it is the strip that
/// decides whether the interior is printed solid.
fn inset_region(region: &Region, thr: f64) -> Region {
    if thr <= 0.0 || region.is_empty() {
        return region.clone();
    }
    hfw_walls::offset_region(region, -thr, (0.25 * thr).max(0.05))
}

/// The ring vertices from one foot to another, feet included, along the shorter way.
///
/// This is the segment that turns two parallel infill lines into one path: the
/// nozzle leaves the first bead, runs along the wall for one spacing, and comes
/// back on the second, so the two lines are joined by a single perimeter bead
/// instead of two separate anchors with a travel between them. The cap is what
/// keeps it from walking the whole outline: a pair whose feet are further apart
/// than `cap` is left alone.
fn ring_walk(rings: &[Vec<V2>], map: &RingMap, a: &Hit, b: &Hit, cap: f64) -> Option<Vec<V2>> {
    let (ra, ia) = *map.at.get(a.seg as usize)?;
    let (rb, ib) = *map.at.get(b.seg as usize)?;
    if ra != rb {
        return None;
    }
    let ring = &rings[ra];
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let forward = || -> (f64, Vec<V2>) {
        let mut out = vec![a.foot];
        let mut len = 0.0;
        let mut at = a.foot;
        let mut i = ia;
        loop {
            let next = (i + 1) % n;
            if next == (ib + 1) % n {
                break;
            }
            let p = ring[next];
            len += at.dist(p);
            out.push(p);
            at = p;
            i = next;
        }
        len += at.dist(b.foot);
        out.push(b.foot);
        (len, out)
    };
    let backward = || -> (f64, Vec<V2>) {
        let mut out = vec![a.foot];
        let mut len = 0.0;
        let mut at = a.foot;
        let mut i = ia;
        loop {
            if i == ib {
                break;
            }
            let p = ring[i];
            len += at.dist(p);
            out.push(p);
            at = p;
            i = (i + n - 1) % n;
        }
        len += at.dist(b.foot);
        out.push(b.foot);
        (len, out)
    };
    let (fwd_len, fwd) = forward();
    let (back_len, back) = backward();
    let (len, walk) = if fwd_len <= back_len {
        (fwd_len, fwd)
    } else {
        (back_len, back)
    };
    (len <= cap).then(|| simplify(&walk, 0.04))
}

/// Drops walk vertices that sit within `tol` of the line through their neighbours.
///
/// The offset ring is traced on a grid, so it arrives with a vertex every few
/// tenths of a millimetre. Those vertices are accurate, but a bead does not need
/// them: they would triple the move count of every layer for a run that is two
/// or three millimetres long, and they would tie the file's size to the offset's
/// grid rather than to the part.
fn simplify(points: &[V2], tol: f64) -> Vec<V2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let (a, b) = (points[0], points[points.len() - 1]);
    let span = b - a;
    let length = a.dist(b);
    let mut far = 0.0;
    let mut at = 0;
    for (i, &p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = if length < 1e-9 {
            p.dist(a)
        } else {
            let (sx, sy) = (span.x, span.y);
            ((a.x - p.x) * sy - (a.y - p.y) * sx).abs() / length
        };
        if d > far {
            far = d;
            at = i;
        }
    }
    if far <= tol {
        return vec![a, b];
    }
    let mut left = simplify(&points[..=at], tol);
    let right = simplify(&points[at..], tol);
    left.pop();
    left.extend(right);
    left
}

/// Joins adjacent infill lines whose facing ends land on the same wall.
///
/// `lines` arrives in the order the family emits it, one line per spacing step,
/// so neighbours in the vector are neighbours on the part. A run then snakes:
/// the first line's far end walks the wall for one spacing, comes back on the
/// second, whose far end walks the wall again for the third. Each step tries
/// both of the next line's ends, so the join happens on whichever side the two
/// feet actually share, and the cap leaves a pair alone when it does not.
/// Appends a vertex unless it sits on the one before it.
///
/// The offset ring is traced at grid resolution, so consecutive vertices can be
/// a fraction of a bead apart, and the infill end usually lands almost exactly on
/// the foot the walk stopped at. A zero-length segment is not a printing move but
/// it does carry a feed and an E value, and the verify pass reads those as an
/// extruded width near zero.
fn push_vertex(line: &mut Line, p: V2, w: f64) {
    if let Some(last) = line.pts.last() {
        if last.dist(p) < 1e-3 {
            return;
        }
    }
    line.pts.push(p);
    line.width.push(w);
}

/// How much shell a layer's sparse fill may spend walking along the wall, in
/// spacings of wall per pair of fill lines.
///
/// The walk exists to turn two fill lines into one continuous path, which saves a
/// retraction and a travel. It costs a bead laid over the inner perimeter that is
/// already printed there, so the material is spent twice on the same spot. That is
/// worth it at the rate of one spacing of wall per pair of lines; it is not worth
/// it on a closed shell, where every line end has a neighbour along the wall and a
/// greedy walk chains the whole layer into one long bead around the part.
///
/// The budget used to be this share of the fill's **whole** path length, and that
/// is what the paragraph above warns about: on a torus layer it permitted 126.5 mm
/// of walk against 180.8 mm of fill — 41 % of the infill path, and the whole of a
/// +9.4 % excess against libslic3r, which walks nothing there. One spacing per pair
/// of lines is what the walk is actually worth, and it is bounded by the number of
/// joins the layer has rather than by the size of the part.
const WALK_PER_PAIR: f64 = 1.5;

fn join_shell_ends(
    lines: &mut Vec<Line>,
    walk: &Walk,
    cap: f64,
    budget: f64,
    air: Option<(&[u64], &SkinGrid)>,
) {
    if lines.len() < 2 || cap <= 0.0 || budget <= 0.0 {
        return;
    }
    let supported = |p: V2| match air {
        Some((mask, grid)) => !grid.is_set(mask, p),
        None => true,
    };
    let (rings, map, index) = (&walk.rings, &walk.map, &walk.index);
    let reach = 2.0 * lines[0].width[0] + 2e-3;
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    let mut current = lines[0].clone();
    let mut spent = 0.0;
    for line in lines.iter().skip(1) {
        let last = *current.pts.last().unwrap_or(&line.pts[0]);
        let from = index.nearest(last, reach);
        let mut merged = false;
        if let Some(from) = &from {
            let mut best: Option<(f64, usize, Vec<V2>)> = None;
            for near in [1usize, 0] {
                let Some(hit) = index.nearest(line.pts[near], reach) else {
                    continue;
                };
                let Some(walked) = ring_walk(rings, map, from, &hit, cap) else {
                    continue;
                };
                if !walked.iter().all(|&p| supported(p)) {
                    continue;
                }
                let len: f64 = walked.windows(2).map(|w| w[0].dist(w[1])).sum();
                if best.as_ref().is_none_or(|(shortest, _, _)| len < *shortest) {
                    best = Some((len, near, walked));
                }
            }
            if let Some((len, near, walk)) = best {
                if spent + len <= budget {
                    let width = line.width[0];
                    for &p in walk.iter().skip(1) {
                        push_vertex(&mut current, p, width);
                    }
                    let order = if near == 1 { [1usize, 0] } else { [0, 1] };
                    for k in order {
                        let w = line.width[k.min(line.width.len() - 1)];
                        push_vertex(&mut current, line.pts[k], w);
                    }
                    spent += len;
                    merged = true;
                }
            }
        }
        if !merged {
            out.push(std::mem::replace(&mut current, line.clone()));
        }
    }
    out.push(current);
    *lines = out;
}

/// Fraction of `lines` whose two ends land on material printed one layer down.
///
/// A bridge bead is only useful when it is pinned at both ends; a line with a
/// free end droops whatever direction it runs in. The probe looks one bead
/// beyond each end because the family generator already extends bead ends into
/// the wall band, so the endpoint may sit past the anchor.
fn anchored_fraction(lines: &[Line], below: &[u64], grid: &SkinGrid, reach: f64) -> f64 {
    let mut total = 0.0;
    let mut anchored = 0.0;
    for line in lines {
        let (a, b) = (line.pts[0], line.pts[1]);
        let len = a.dist(b);
        if len <= 0.0 {
            continue;
        }
        total += len;
        let u = (b - a) * (1.0 / len);
        let held = |p: V2, out: V2| grid.is_set(below, p) || grid.is_set(below, p + out * reach);
        if held(a, -u) && held(b, u) {
            anchored += len;
        }
    }
    if total > 0.0 {
        anchored / total
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
/// Generates solid and sparse infill for one layer.
///
/// `z` is the layer's print height: the curved patterns' shapes follow it, which
/// is what makes them interlock between layers. The line families ignore it.
pub fn infill_layer(
    region: &Region,
    cache: &MaskCache,
    k: usize,
    z: f64,
    p: &WallParams,
    ip: &InfillParams,
    combine: Option<&Combine>,
) -> Vec<Line> {
    infill_layer_with_below(region, cache, k, z, (p, ip), (p, ip), combine)
}

/// Like [`infill_layer`], but classify support using the preceding layer's own
/// wall band and fill settings. On the first layer the second pair is ignored.
pub fn infill_layer_with_below(
    region: &Region,
    cache: &MaskCache,
    k: usize,
    z: f64,
    (p, ip): (&WallParams, &InfillParams),
    (wall_below, fill_below): (&WallParams, &InfillParams),
    combine: Option<&Combine>,
) -> Vec<Line> {
    if region.rings.is_empty() || !ip.validate() {
        return Vec::new();
    }
    let thr_solid = ip.skin_offset(p);
    let solid = cache.solid_bits_for(k, ip, thr_solid);
    let top_skin = cache.top_skin_bits(k, ip.top_layers);
    let air = cache.air_below_bits(k);
    let below = cache.below_bits(k);
    let grid = *cache.grid();
    let thr = ip.inner_offset(p);
    let rb = region.bounds();
    let index = SegIndex::new(
        region.segments(),
        rb.grown(thr + ip.step + 1.0),
        (0.5 * thr).max(0.3),
    );
    let all_solid = ip.density >= 0.999;
    // The air mask is the *whole* step-out; only the part that is anchored on two
    // opposite sides is a span the bridge pass can print. The rest is an overhang's
    // own layer, which both references print as plain solid infill - so it has to stay
    // in the solid mask instead of being dropped when no bridge covers it.
    let over_air: Vec<u64> = solid.iter().zip(&air).map(|(s, a)| s & a).collect();
    let air_spans = anchored_both_sides(&over_air, &below, &grid.grid);
    let inset = inset_region(region, thr);
    let inset_solid = inset_region(region, thr_solid);
    let inner = anchor_walk(&inset, thr, ip);
    let mut covered = solid.clone();
    for (c, a) in covered.iter_mut().zip(&air_spans) {
        *c &= !*a;
    }
    // The vertical-shell band is a ring, not a skin area: it is filled along its own
    // direction, so it is taken out of the masks the skin pattern fills. A rectilinear
    // family crossing a one-bead ring loses the curved end gap of every chord (measured
    // 9-18 % of the ring on a sphere); a concentric loop is the ring itself.
    let shell = cache.shell_bits(k, ip, thr_solid);
    let mut skin_covered = covered.clone();
    for (c, s) in skin_covered.iter_mut().zip(&shell) {
        *c &= !*s;
    }
    let mut sparse = covered.clone();
    for (s, a) in sparse.iter_mut().zip(&air) {
        *s |= *a;
    }
    if let Some(combine) = combine {
        for (s, strip) in sparse.iter_mut().zip(combine.strip) {
            *s |= *strip;
        }
    }
    let mut covered_top = skin_covered.clone();
    for (c, t) in covered_top.iter_mut().zip(&top_skin) {
        *c &= *t;
    }
    let mut covered_bottom = skin_covered.clone();
    for (c, t) in covered_bottom.iter_mut().zip(&top_skin) {
        *c &= !*t;
    }
    let small = if !all_solid && ip.density > 0.0 && ip.solid_below_area > 0.0 {
        small_island_bits(&inset, &grid, ip.solid_below_area)
    } else {
        None
    };
    let every = ip.solid_every > 0 && k % ip.solid_every == 0;
    let mut forced = vec![0u64; sparse.len()];
    if every && !all_solid && ip.density > 0.0 {
        let own = grid.packed(region);
        for (word, (own, skip)) in forced.iter_mut().zip(own.iter().zip(&sparse)) {
            *word = *own & !*skip;
        }
    }
    if let Some(small) = &small {
        for (word, bits) in forced.iter_mut().zip(small) {
            *word |= *bits;
        }
    }
    if !all_solid {
        for (skip, word) in sparse.iter_mut().zip(&forced) {
            *skip |= *word;
        }
    }
    let forced_solid = !all_solid && forced.iter().any(|word| *word != 0);
    let (mut covered_top, mut covered_bottom) = (covered_top, covered_bottom);
    if forced_solid {
        for (t, f) in covered_top.iter_mut().zip(&forced) {
            *t &= !*f;
        }
        for (b, f) in covered_bottom.iter_mut().zip(&forced) {
            *b &= !*f;
        }
    }
    let cx = Ctx {
        region,
        inset: &inset,
        inset_solid: &inset_solid,
        index: &index,
        grid: &grid,
        mask: &covered,
        thr,
        ip,
        all_solid,
        width: ip.width,
        anchor: ip.anchor_length(),
    };
    let cx_sparse = Ctx {
        mask: &sparse,
        ..cx
    };
    let solid_width = ip.solid_width();
    let top_width = ip.top_solid_width();
    let top_pitch = ip.solid_spacing(top_width);
    let mut lines = Vec::new();
    if all_solid {
        // A skin is solid from wall to wall; the infill anchor is a *sparse* fill
        // setting, and applying it here pushed every skin line up to two bead widths
        // into the shell (docs/BUGS.md B-10). Measured on the Benchy: it added
        // 237 mm3 to the skin class, and without it the class is 2716 against the
        // reference mean's 2707.
        let cx_solid = Ctx {
            width: top_width,
            anchor: 0.0,
            ..cx
        };
        let filled = if ip.top_pattern == SkinPattern::Concentric {
            concentric_skin(&grid, &sparse, top_pitch, top_width, Kind::Solid)
        } else if matches!(
            ip.top_pattern,
            SkinPattern::HilbertCurve
                | SkinPattern::ArchimedeanChords
                | SkinPattern::OctagramSpiral
        ) {
            curve_skin(&grid, &sparse, ip.top_pattern, top_width, top_pitch)
        } else {
            let mut out = Vec::new();
            for deg in skin_angles(ip.top_pattern, k) {
                out.extend(family(&cx_solid, deg.to_radians(), top_pitch, true));
            }
            out
        };
        lines.extend(filled);
    } else {
        for (mask, pattern, width) in [
            (&covered_bottom, ip.bottom_pattern, solid_width),
            (&covered_top, ip.top_pattern, top_width),
        ] {
            if mask.iter().all(|w| *w == 0) {
                continue;
            }
            let pitch = ip.solid_spacing(width);
            let cx_solid = Ctx {
                mask,
                width,
                anchor: 0.0,
                all_solid: false,
                ..cx
            };
            let filled = if pattern == SkinPattern::Concentric {
                concentric_skin(&grid, mask, pitch, width, Kind::Solid)
            } else if matches!(
                pattern,
                SkinPattern::HilbertCurve
                    | SkinPattern::ArchimedeanChords
                    | SkinPattern::OctagramSpiral
            ) {
                curve_skin(&grid, mask, pattern, width, pitch)
            } else {
                let mut out = Vec::new();
                for deg in skin_angles(pattern, k) {
                    out.extend(family(&cx_solid, deg.to_radians(), pitch, true));
                }
                out
            };
            lines.extend(filled);
        }
        lines.extend(cache.shell_lines(k, ip, thr_solid, solid_width));
    }
    if forced_solid {
        let only_sparse = forced.clone();
        let cx_forced = Ctx {
            mask: &only_sparse,
            width: top_width,
            anchor: 0.0,
            ..cx
        };
        let filled = if ip.top_pattern == SkinPattern::Concentric {
            concentric_skin(&grid, &only_sparse, top_pitch, top_width, Kind::Solid)
        } else if matches!(
            ip.top_pattern,
            SkinPattern::HilbertCurve
                | SkinPattern::ArchimedeanChords
                | SkinPattern::OctagramSpiral
        ) {
            curve_skin(&grid, &only_sparse, ip.top_pattern, top_width, top_pitch)
        } else {
            let mut out = Vec::new();
            for deg in skin_angles(ip.top_pattern, k) {
                out.extend(family(&cx_forced, deg.to_radians(), top_pitch, true));
            }
            out
        };
        lines.extend(filled);
    }
    if air_spans.iter().any(|w| *w != 0) {
        let cx_bridge = Ctx {
            region,
            inset: &inset,
            inset_solid: &inset_solid,
            index: &index,
            grid: &grid,
            mask: &air_spans,
            thr,
            ip,
            all_solid: false,
            width: ip.bridge.width,
            anchor: ip.anchor_length(),
        };
        let candidates: Vec<f64> = match ip.bridge.angle {
            Some(deg) => vec![deg],
            None => vec![0.0, 45.0, 90.0, 135.0],
        };
        let mut best: Option<(f64, Vec<Line>)> = None;
        for deg in candidates {
            let candidate = family(&cx_bridge, deg.to_radians(), ip.bridge.spacing(), true);
            if candidate.is_empty() {
                continue;
            }
            let score = anchored_fraction(&candidate, &below, &grid, ip.bridge.width);
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, candidate));
            }
        }
        if let Some((_, bridge)) = best {
            if ip.bridge.cross_hatch {
                lines.extend(cross_hatch(&air_spans, &grid, ip.bridge.width));
            }
            let limit = ip.bridge.max_length;
            for mut line in bridge {
                let span = line.pts[0].dist(line.pts[1]);
                line.kind = if limit > 0.0 && span > limit {
                    Kind::Solid
                } else {
                    Kind::Bridge
                };
                lines.push(line);
            }
        }
    }
    if !all_solid && ip.density > 0.0 {
        let spacing = ip.sparse_spacing();
        if ip.is_curved() {
            let rb = region.bounds();
            let cell = ip.pattern_cell().unwrap_or(0.0);
            let origin = if cell > 0.0 {
                V2::new(
                    (rb.min.x / cell).floor() * cell,
                    (rb.min.y / cell).floor() * cell,
                )
            } else {
                rb.min
            };
            let (width, height) = (rb.max.x - origin.x, rb.max.y - origin.y);
            let curves = match ip.pattern {
                Pattern::Gyroid => curves::gyroid(width, height, ip.width, ip.density, z, origin),
                _ => curves::honeycomb3d(width, height, ip.width, ip.density, z, k, origin),
            };
            let clip = curves::Clip {
                index: &index,
                thr,
                grid: &grid.grid,
                excluded: &sparse,
                step: ip.step,
                anchor: ip.anchor_length(),
                width: ip.width,
            };
            lines.extend(curves::curved(&clip, &curves, ip.width));
        }
        let own = grid.packed(region);
        let free: Vec<u64> = own
            .iter()
            .zip(&sparse)
            .map(|(part, skip)| *part & !*skip)
            .collect();
        let cx_free = Ctx {
            mask: &free,
            ..cx_sparse
        };
        if ip.pattern == Pattern::Concentric {
            lines.extend(concentric_skin(
                &grid,
                &free,
                spacing,
                ip.width,
                Kind::Infill,
            ));
        } else if ip.pattern == Pattern::Honeycomb {
            lines.extend(honeycomb_fill(&cx_free, spacing));
        }
        // Multi-direction patterns share their crossings, so each family carries a
        // proportional part of the layer rather than all of it.
        let first_family_line = lines.len();
        for angle in ip.sparse_angles(k) {
            let mut family_lines = if ip.pattern == Pattern::ZigZag {
                let cx_bare = Ctx {
                    anchor: 0.0,
                    ..cx_sparse
                };
                let bare = family(&cx_bare, angle.to_radians(), spacing, false);
                link_zigzag(bare, &cx_free, 1.6 * spacing, ip.anchor_length())
            } else {
                let mut runs = family(&cx_sparse, angle.to_radians(), spacing, false);
                if let Some(inner) = &inner {
                    // One spacing of wall per pair of lines, which is the most a saved retraction is
                    // worth — see WALK_PER_PAIR.
                    let budget = WALK_PER_PAIR * spacing * runs.len().saturating_sub(1) as f64;
                    join_shell_ends(&mut runs, inner, ip.anchor_max, budget, Some((&air, &grid)));
                }
                runs
            };
            lines.append(&mut family_lines);
        }
        // The bead the references carry, set as a bead rather than as a multiplier: their
        // deposited material per millimetre of grid path is 0.0714 mm2 at 15 % density and
        // at 50 %, which is a 0.357 mm bead for a 0.4 mm width and does not move with the
        // density. A proportional scale would follow this engine's own widths instead, and
        // those do move - sparse lines on a 15 % sphere come out at 0.389 mm already.
        if !ip.sparse_angles(k).is_empty() {
            let bead = ip.sparse_bead();
            for line in &mut lines[first_family_line..] {
                line.width.fill(bead);
            }
        }
    }
    if let Some(combine) = combine {
        if combine.layers > 1 && combine.extra.iter().any(|w| *w != 0) {
            let not_extra: Vec<u64> = combine.extra.iter().map(|word| !*word).collect();
            let cx_combined = Ctx {
                mask: &not_extra,
                width: ip.width,
                all_solid: false,
                ..cx
            };
            let spacing = ip.sparse_spacing();
            for angle in ip.sparse_angles(k) {
                let mut combined_lines = family(&cx_combined, angle.to_radians(), spacing, false);
                if let Some(inner) = &inner {
                    // The same budget as the sparse path above, for the same reason.
                    let budget =
                        WALK_PER_PAIR * spacing * combined_lines.len().saturating_sub(1) as f64;
                    join_shell_ends(
                        &mut combined_lines,
                        inner,
                        ip.anchor_max,
                        budget,
                        Some((&air, &grid)),
                    );
                }
                // The bead, not just the multiplier: a combined layer stands in for N
                // plain ones, so it has to carry their bead as well as their flow - 12 %
                // too much material otherwise, which is what the test that weighs the two
                // against each other found.
                let bead = ip.sparse_bead();
                for line in &mut combined_lines {
                    line.flow = combine.layers as f64;
                    line.width.fill(bead);
                }
                lines.extend(combined_lines);
            }
        }
    }
    let top_skin = cache.top_skin_bits(k, ip.top_layers);
    mark_top_skin(&mut lines, &top_skin, &grid.grid);
    // A solid line resting on sparse fill has nothing continuous under it: at 15 %
    // the beads below are 2.7 mm apart, so the reference prints that layer as a
    // bridge. The class is what carries the bridge speed and fan; the plastic is a
    // separate change, because this engine's bridge bead is the same width as its
    // solid one (docs/BUGS.md, "internal bridges").
    // A layer printed solid for its own reasons is not bridging across anything: it
    // is solid from edge to edge, and the reference does not treat it as a bridge
    // either.
    // A solid line resting on sparse fill has nothing continuous under it: at 15 % the beads
    // below are 2.7 mm apart, so the reference prints that layer as a bridge. The class is what
    // carries the bridge speed and fan; the plastic is a separate change.
    let over_sparse = cache.sparse_below_bits(k, fill_below, wall_below);
    if !all_solid && !forced_solid && over_sparse.iter().any(|w| *w != 0) {
        // One mask, one owner. A span over *air* is the air-mask pass's job - it runs
        // earlier in this function and emits the `Kind::Bridge` family - so this pass
        // must not emit a second family over the same cells. That is what doubled the
        // underside at bridge30's z=16.2 and overhang_span's z=12.2: two families over
        // one mask, measured as 601.6 mm and 657.0 mm of bead on bridge30's layer and
        // 1840.0 mm and 2264.7 mm on overhang_span's (docs/BUGS.md, B-8). What is left
        // here is the other claim: a solid line resting on *sparse fill*, where the beads
        // below are 2.7 mm apart at 15 %, is an internal bridge. It is `!air` by
        // construction, so the two families cannot share a cell.
        let below = cache.below_bits(k);
        let bridged: Vec<u64> = solid
            .iter()
            .zip(&over_sparse)
            .zip(&air)
            .map(|((s, o), a)| s & o & !a)
            .collect();

        // A bridge needs a gap to cross. A one-bead ring resting on sparse fill has one
        // anchor and no span, and the references print it as plain solid infill; a plate
        // over a void does span, and they bridge it. The depth of the region is what tells
        // them apart - half a bead for the ring, half the span for the plate - so the test
        // is a length, not a bead count.
        // 1.5 beads deep, so the region is at least about three beads across: a runner
        // narrower than that is a wall-adjacent band the references print as solid fill.
        // Measured on a 150-layer sphere this takes the tagged layers from 82 to 2, which
        // is what both references produce, and leaves bridge30's five where they were.
        let spans = interior_depth(&bridged, &grid.grid) >= 1.5 * ip.bridge.width;
        if spans && bridged.iter().any(|w| *w != 0) {
            let cx_bridge_inner = Ctx {
                mask: &bridged,
                width: ip.bridge.width,
                anchor: ip.anchor_length(),
                ..cx
            };
            let spacing = ip.bridge.spacing();
            let candidates: Vec<f64> = match ip.bridge.internal_direction() {
                Some(deg) => vec![deg],
                None => vec![0.0, 45.0, 90.0, 135.0],
            };
            let mut best: Option<(f64, Vec<Line>)> = None;
            for deg in candidates {
                let candidate = family(&cx_bridge_inner, deg.to_radians(), spacing, true);
                if candidate.is_empty() {
                    continue;
                }
                let score = anchored_fraction(&candidate, &below, &grid, ip.bridge.width);
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, candidate));
                }
            }
            if let Some((_, mut bridge)) = best {
                bridge::replace_solids(&mut lines, &grid, &bridged, &bridge, spacing);
                // Internal bridge only: the `Kind::Bridge` half of this family was the duplicate
                // removed above. The writer still thickens the air path's bead (one nozzle
                // diameter tall) and leaves this one at the layer height - a bridge on
                // sparse fill is supported already, and thickening it double-prints over
                // that support (docs/BUGS.md, B-4).
                let limit = ip.bridge.max_length;
                for line in &mut bridge {
                    let len = line.pts[0].dist(line.pts[1]);
                    line.kind = if limit > 0.0 && len > limit {
                        Kind::Solid
                    } else {
                        Kind::InternalBridge
                    };
                }
                lines.extend(bridge);
            }
        }
    }
    lines
}

/// How deep the deepest set cell sits inside `mask`, in millimetres.
///
/// A bridge needs something to span. This engine marks a layer as bridging where its
/// solid fill rests on sparse fill, which is right for a plate over a void and wrong for a
/// one-bead ring hugging a wall: measured on a 150-layer sphere it tagged **82 layers** as
/// bridges where both references tag two (docs/BUGS.md). The ring's depth is half its
/// width; a plate's is half its span, so the depth separates them without a constant that
/// depends on the shape.
fn interior_depth(mask: &[u64], g: &Grid) -> f64 {
    let (nx, ny) = (g.nx, g.ny);
    if nx == 0 || ny == 0 {
        return 0.0;
    }
    let set = |ix: usize, iy: usize| cell_set(mask, g, ix as i64, iy as i64);
    // Two-pass chamfer: forward from the top-left, backward from the bottom-right.
    let far = 1e9f64;
    let mut d = vec![far; nx * ny];
    for iy in 0..ny {
        for ix in 0..nx {
            let i = iy * nx + ix;
            if !set(ix, iy) {
                d[i] = 0.0;
                continue;
            }
            let mut m = far;
            if ix > 0 {
                m = m.min(d[i - 1] + 1.0);
            }
            if iy > 0 {
                m = m.min(d[i - nx] + 1.0);
                if ix > 0 {
                    m = m.min(d[i - nx - 1] + std::f64::consts::SQRT_2);
                }
                if ix + 1 < nx {
                    m = m.min(d[i - nx + 1] + std::f64::consts::SQRT_2);
                }
            }
            d[i] = m;
        }
    }
    for iy in (0..ny).rev() {
        for ix in (0..nx).rev() {
            let i = iy * nx + ix;
            if d[i] == 0.0 {
                continue;
            }
            let mut m = d[i];
            if ix + 1 < nx {
                m = m.min(d[i + 1] + 1.0);
            }
            if iy + 1 < ny {
                m = m.min(d[i + nx] + 1.0);
                if ix > 0 {
                    m = m.min(d[i + nx - 1] + std::f64::consts::SQRT_2);
                }
                if ix + 1 < nx {
                    m = m.min(d[i + nx + 1] + std::f64::consts::SQRT_2);
                }
            }
            d[i] = m;
        }
    }
    d.iter().fold(0.0f64, |a, b| a.max(*b)) * g.h
}

/// The components of `mask` that are anchored on **two opposite sides**.
///
/// A bridge is a span: both ends rest on something, and the middle is over air. A cantilever's
/// underside is over air too, and it rests on one side only - which is the difference the references
/// draw between a bridge and an overhang. Measured on the three overhang fixtures with the thick
/// bridge bead on, the "solid over air" test alone picked the whole cantilever underside (44 000
/// cells, 440 mm² on the coupon) and put those shapes at +7.2 %, +7.7 % and +2.6 % of the reference
/// mean, against -1.6 %, -1.0 % and -2.1 % before (docs/BUGS.md, B-4).
///
/// The test is a box test: material below must be present just outside the component's bounding box
/// on both sides of one axis. A diagonal span can defeat it, and no fixture has one yet.
fn anchored_both_sides(mask: &[u64], below: &[u64], g: &Grid) -> Vec<u64> {
    let (nx, ny) = (g.nx, g.ny);
    let mut out = vec![0u64; mask.len()];
    if nx == 0 || ny == 0 {
        return out;
    }
    let set = |ix: i64, iy: i64| {
        ix >= 0 && iy >= 0 && (ix as usize) < nx && (iy as usize) < ny && cell_set(mask, g, ix, iy)
    };
    let under = |ix: i64, iy: i64| {
        ix >= 0 && iy >= 0 && (ix as usize) < nx && (iy as usize) < ny && cell_set(below, g, ix, iy)
    };
    let mut seen = vec![false; nx * ny];
    let mut stack: Vec<usize> = Vec::new();
    let mut cells: Vec<usize> = Vec::new();
    for start in 0..nx * ny {
        if seen[start] || !set((start % nx) as i64, (start / nx) as i64) {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        cells.clear();
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0usize, usize::MAX, 0usize);
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (ix, iy) = (i % nx, i / nx);
            x0 = x0.min(ix);
            x1 = x1.max(ix);
            y0 = y0.min(iy);
            y1 = y1.max(iy);
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (jx, jy) = (ix as i64 + dx, iy as i64 + dy);
                if set(jx, jy) {
                    let j = jy as usize * nx + jx as usize;
                    if !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let mut left = false;
        let mut right = false;
        let mut low = false;
        let mut high = false;
        for y in y0..=y1 {
            left |= under(x0 as i64 - 1, y as i64);
            right |= under(x1 as i64 + 1, y as i64);
        }
        for x in x0..=x1 {
            low |= under(x as i64, y0 as i64 - 1);
            high |= under(x as i64, y1 as i64 + 1);
        }
        if (left && right) || (low && high) {
            for &i in &cells {
                out[i / 64] |= 1u64 << (i % 64);
            }
        }
    }
    out
}

/// Cells that belong to an island too small to print sparse.
///
/// The reference dialect applies the threshold to each *island*, not to the
/// layer: a small part prints solid, and a small boss standing on a large base
/// prints solid while the base around it stays sparse. Islands are the
/// even-depth rings, each with the odd-depth rings that hang directly off it;
/// a ring's parent is the smallest ring containing it, which is what separates
/// a hole in one island from a hole in a neighbour.
fn small_island_bits(region: &Region, grid: &SkinGrid, threshold: f64) -> Option<Vec<u64>> {
    let n = region.rings.len();
    if n == 0 {
        return None;
    }
    let areas: Vec<f64> = region
        .rings
        .iter()
        .map(|ring| hfw_kernel::ring_signed_area(ring).abs())
        .collect();
    let mut depth = vec![0usize; n];
    let mut parent = vec![usize::MAX; n];
    for i in 0..n {
        let probe = region.rings[i][0];
        for j in 0..n {
            if i == j || !hfw_kernel::ring_contains(&region.rings[j], probe) {
                continue;
            }
            depth[i] += 1;
            if parent[i] == usize::MAX || areas[j] < areas[parent[i]] {
                parent[i] = j;
            }
        }
    }
    let mut mask = vec![0u64; grid.words];
    let mut any = false;
    for island in 0..n {
        if depth[island] % 2 != 0 {
            continue;
        }
        let mut rings: Vec<Vec<V2>> = vec![region.rings[island].clone()];
        let mut net = areas[island];
        for hole in 0..n {
            if depth[hole] % 2 == 1 && parent[hole] == island {
                net -= areas[hole];
                rings.push(region.rings[hole].clone());
            }
        }
        if net > threshold || net <= 0.0 {
            continue;
        }
        let packed = pack(&scan_inside(&Region::new(rings), &grid.grid));
        for (word, bits) in mask.iter_mut().zip(&packed) {
            *word |= *bits;
        }
        any = true;
    }
    any.then_some(mask)
}

/// The directions a skin pattern prints on layer `k`.
///
/// A solid surface is short beads, so the pattern only decides which way they
/// run: flipping between layers (rectilinear) makes a solid block cross itself,
/// keeping one direction (monotonic) leaves the nozzle sweeping the same way
/// across the face every time, and never flipping (aligned) keeps a tall solid
/// column drawn the same way from bottom to top.
fn skin_angles(pattern: SkinPattern, k: usize) -> Vec<f64> {
    match pattern {
        SkinPattern::Rectilinear => {
            if k % 2 == 0 {
                vec![45.0]
            } else {
                vec![135.0]
            }
        }
        SkinPattern::Monotonic | SkinPattern::MonotonicLines => vec![45.0],
        SkinPattern::AlignedRectilinear => vec![45.0],
        SkinPattern::Concentric
        | SkinPattern::HilbertCurve
        | SkinPattern::ArchimedeanChords
        | SkinPattern::OctagramSpiral => Vec::new(),
    }
}

/// Draws `mask` as loops inset from its own boundary, `spacing` apart.
///
/// The loops are the iso-lines of a chamfer distance transform of the mask, so a
/// skin with a hole gets loops inside the hole as well, and a concave corner is
/// followed rather than spanned. Level `j` sits half a bead in from the edge,
/// which is what makes the first loop touch the surface on both sides.
fn concentric_skin(
    grid: &SkinGrid,
    mask: &[u64],
    spacing: f64,
    width: f64,
    kind: Kind,
) -> Vec<Line> {
    concentric_skin_capped(grid, mask, spacing, width, kind, usize::MAX)
}

fn shell_line(pts: Vec<V2>, width: f64, flow: f64) -> Line {
    Line {
        width: vec![width; pts.len()],
        pts,
        closed: false,
        kind: Kind::Solid,
        overhang: 0.0,
        object: 0,
        flow,
    }
}

/// The same loops, but at most `levels` of them.
fn concentric_skin_capped(
    grid: &SkinGrid,
    mask: &[u64],
    spacing: f64,
    width: f64,
    kind: Kind,
    layers_cap: usize,
) -> Vec<Line> {
    let g = &grid.grid;
    if !(spacing.is_finite() && spacing > 0.0) || mask.iter().all(|w| *w == 0) {
        return Vec::new();
    }
    let set: Vec<bool> = (0..g.len())
        .map(|id| (mask[id / 64] >> (id % 64)) & 1 == 1)
        .collect();
    let mut dist = chamfer_cells(g, &set);
    let ceiling = (g.nx + g.ny) as f64;
    for d in dist.iter_mut() {
        if !d.is_finite() {
            *d = ceiling;
        }
    }
    let deepest = dist.iter().cloned().fold(0.0f64, f64::max) * g.h;
    let levels = ((deepest / spacing).floor() as usize)
        .min(g.nx.max(g.ny))
        .min(layers_cap);
    let nan = vec![f64::NAN; g.len()];
    let mut out = Vec::new();
    for j in 0..levels {
        let target = (j as f64 + 0.5) * spacing;
        let phi: Vec<f64> = dist.iter().map(|d| d * g.h - target).collect();
        for raw in hfw_walls::contour::trace(g, &phi, &nan, &nan) {
            if raw.pts.len() < 2 {
                continue;
            }
            let n = raw.pts.len();
            let line = Line {
                pts: raw.pts,
                width: vec![width; n],
                closed: raw.closed,
                kind,
                overhang: 0.0,
                object: 0,
                flow: 1.0,
            };
            if line.length() < width {
                continue;
            }
            out.push(line);
        }
    }
    out
}

/// Draws `mask` with one of the plane-path curves, clipped to the mask.
fn curve_skin(
    grid: &SkinGrid,
    mask: &[u64],
    pattern: SkinPattern,
    width: f64,
    spacing: f64,
) -> Vec<Line> {
    let mut bounds = hfw_kernel::Bounds::empty();
    let g = &grid.grid;
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if (mask[id / 64] >> (id % 64)) & 1 == 1 {
                bounds.add(g.pos(ix, iy));
            }
        }
    }
    if bounds.is_empty() {
        return Vec::new();
    }
    bounds = bounds.grown(spacing);
    let path = match pattern {
        SkinPattern::HilbertCurve => curves::hilbert(bounds, spacing),
        SkinPattern::ArchimedeanChords => curves::archimedean(bounds, spacing),
        SkinPattern::OctagramSpiral => curves::octagram(bounds, spacing),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for run in curves::clip_to_mask(g, mask, &path, width) {
        if run.len() < 2 {
            continue;
        }
        let n = run.len();
        out.push(Line {
            pts: run,
            width: vec![width; n],
            closed: false,
            kind: Kind::Solid,
            overhang: 0.0,
            object: 0,
            flow: 1.0,
        });
    }
    out
}

/// One perimeter loop hugging the part of layer `k` that hangs over air.
///
/// Upstream's "extra perimeters on overhangs" exists because a bridge anchor and
/// a leaning wall both want a loop the ordinary wall band does not put there: the
/// band follows the outline, while the unsupported crescent is a feature of its
/// own. The loop is the iso-line of the overhang mask one bead in from its own
/// boundary, so it follows the crescent rather than the part, and it is emitted
/// as the outermost side loop so the writer gives it the outer-wall speed.
pub fn overhang_perimeter(
    region: &Region,
    cache: &MaskCache,
    k: usize,
    p: &WallParams,
    ip: &InfillParams,
) -> Vec<Line> {
    if k == 0 || region.is_empty() || !ip.validate() {
        return Vec::new();
    }
    let own = cache.own_bits(k);
    let below = cache.below_bits(k);
    let mut overhang: Vec<u64> = own.iter().zip(&below).map(|(o, b)| o & !*b).collect();
    let thr = ip.inner_offset(p);
    let index = SegIndex::new(
        region.segments(),
        region.bounds().grown(thr + ip.step + 1.0),
        (0.5 * thr).max(0.3),
    );
    let grid = *cache.grid();
    let g = &grid.grid;
    let mut kept = 0usize;
    for (iy, ix) in (0..g.ny).flat_map(|iy| (0..g.nx).map(move |ix| (iy, ix))) {
        let id = iy * g.nx + ix;
        if (overhang[id / 64] >> (id % 64)) & 1 == 0 {
            continue;
        }
        if index.nearest(g.pos(ix, iy), thr).is_some() {
            overhang[id / 64] &= !(1u64 << (id % 64));
        } else {
            kept += 1;
        }
    }
    if kept < 8 {
        return Vec::new();
    }
    let width = p.outer_width();
    let mut out = concentric_skin_capped(&grid, &overhang, width, width, Kind::Side(0), 1);
    for line in &mut out {
        line.overhang = 1.0;
    }
    out
}

/// Distance in grid cells from every set cell to the nearest unset one.
///
/// Two-pass chamfer with the exact-neighbour weights: four orthogonal passes of
/// one cell and four diagonal ones of the square root of two. The approximation
/// is off by at most two percent, which is under the clearance between two
/// beads, so a loop traced on it lands where a loop traced on an exact field
/// would.
fn chamfer_cells(g: &Grid, set: &[bool]) -> Vec<f64> {
    const DIAG: f64 = std::f64::consts::SQRT_2;
    let (nx, ny) = (g.nx, g.ny);
    let mut d = vec![f64::INFINITY; nx * ny];
    for id in 0..nx * ny {
        if !set[id] {
            d[id] = 0.0;
        }
    }
    let relax = |d: &mut Vec<f64>, id: usize, from: usize, step: f64| {
        let candidate = d[from] + step;
        if candidate < d[id] {
            d[id] = candidate;
        }
    };
    for iy in 0..ny {
        for ix in 0..nx {
            let id = iy * nx + ix;
            if ix > 0 {
                relax(&mut d, id, id - 1, 1.0);
            }
            if iy > 0 {
                relax(&mut d, id, id - nx, 1.0);
            }
            if ix > 0 && iy > 0 {
                relax(&mut d, id, id - nx - 1, DIAG);
            }
            if ix + 1 < nx && iy > 0 {
                relax(&mut d, id, id - nx + 1, DIAG);
            }
        }
    }
    for iy in (0..ny).rev() {
        for ix in (0..nx).rev() {
            let id = iy * nx + ix;
            if ix + 1 < nx {
                relax(&mut d, id, id + 1, 1.0);
            }
            if iy + 1 < ny {
                relax(&mut d, id, id + nx, 1.0);
            }
            if ix + 1 < nx && iy + 1 < ny {
                relax(&mut d, id, id + nx + 1, DIAG);
            }
            if ix > 0 && iy + 1 < ny {
                relax(&mut d, id, id + nx - 1, DIAG);
            }
        }
    }
    d
}

/// Promotes solid lines that land on the visible top surface to `TopSolid`.
///
/// Each line is judged at its midpoint: solid lines here are one bead wide and
/// shorter than a few beads, so a line straddling the skin boundary is off by
/// at most one bead on the last solid layer.
fn mark_top_skin(lines: &mut [Line], top_skin: &[u64], grid: &Grid) {
    for line in lines.iter_mut() {
        if line.kind != Kind::Solid || line.pts.is_empty() {
            continue;
        }
        let mid = midpoint(line);
        let ix = ((mid.x - grid.origin.x) / grid.h).floor() as i64;
        let iy = ((mid.y - grid.origin.y) / grid.h).floor() as i64;
        if cell_set(top_skin, grid, ix, iy) {
            line.kind = Kind::TopSolid;
        }
    }
}

fn midpoint(line: &Line) -> V2 {
    let first = line.pts[0];
    let last = *line.pts.last().unwrap_or(&first);
    V2::new(0.5 * (first.x + last.x), 0.5 * (first.y + last.y))
}

/// Two strands per gap, crossing corner to corner.
///
/// Each gap is flooded into a component and its diagonal is clipped to the cells
/// that are actually air, so an irregular overhang gets a chord and not a box.
fn cross_hatch(air: &[u64], grid: &SkinGrid, width: f64) -> Vec<Line> {
    let g = grid.grid;
    let mut visited = vec![false; g.nx * g.ny];
    let mut out = Vec::new();
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if visited[id] || !cell_set(air, &g, ix as i64, iy as i64) {
                continue;
            }
            visited[id] = true;
            let mut stack = vec![(ix, iy)];
            let (mut x0, mut x1, mut y0, mut y1) = (ix, ix, iy, iy);
            while let Some((cx, cy)) = stack.pop() {
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                y0 = y0.min(cy);
                y1 = y1.max(cy);
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (ux, uy) = (cx as i64 + dx, cy as i64 + dy);
                    if ux < 0 || uy < 0 || ux >= g.nx as i64 || uy >= g.ny as i64 {
                        continue;
                    }
                    let (ux, uy) = (ux as usize, uy as usize);
                    let uid = uy * g.nx + ux;
                    if visited[uid] || !cell_set(air, &g, ux as i64, uy as i64) {
                        continue;
                    }
                    visited[uid] = true;
                    stack.push((ux, uy));
                }
            }
            for (ax, ay, bx, by) in [(x0, y0, x1, y1), (x0, y1, x1, y0)] {
                if let Some(line) = chord(air, &g, (ax, ay), (bx, by), width) {
                    out.push(line);
                }
            }
        }
    }
    out
}

fn cell_set(mask: &[u64], g: &Grid, ix: i64, iy: i64) -> bool {
    if ix < 0 || iy < 0 || ix >= g.nx as i64 || iy >= g.ny as i64 {
        return false;
    }
    let id = iy as usize * g.nx + ix as usize;
    (mask[id / 64] >> (id % 64)) & 1 == 1
}
/// Longest run of air cells along a cell-space chord, as a bridge strand.
fn chord(air: &[u64], g: &Grid, a: (usize, usize), b: (usize, usize), width: f64) -> Option<Line> {
    let into = |t: f64| -> (i64, i64) {
        (
            (a.0 as f64 + (b.0 as f64 - a.0 as f64) * t).round() as i64,
            (a.1 as f64 + (b.1 as f64 - a.1 as f64) * t).round() as i64,
        )
    };
    let inside = |t: f64| -> bool {
        let (ix, iy) = into(t);
        cell_set(air, g, ix, iy)
    };
    let span = (b.0 as f64 - a.0 as f64)
        .abs()
        .max((b.1 as f64 - a.1 as f64).abs());
    let steps = span.ceil().max(1.0) as usize;
    let (mut best, mut best_from, mut run_from) = (0.0f64, 0.0f64, None::<f64>);
    for j in 0..=steps {
        let t = j as f64 / steps as f64;
        if inside(t) {
            let s = *run_from.get_or_insert(t);
            if t - s > best {
                best = t - s;
                best_from = s;
            }
        } else {
            run_from = None;
        }
    }
    let length = best * span * g.h;
    if length < 2.0 * width {
        return None;
    }
    let step = 1.0 / steps as f64;
    let edge = |inside_t: f64, out_t: f64| -> f64 {
        let (mut i, mut o) = (inside_t, out_t);
        for _ in 0..24 {
            let mid = 0.5 * (i + o);
            if inside(mid) {
                i = mid;
            } else {
                o = mid;
            }
        }
        i
    };
    let t0 = edge(best_from, (best_from - step).max(0.0));
    let t1 = edge(best_from + best, (best_from + best + step).min(1.0));
    let at = |t: f64| -> V2 {
        let (ix, iy) = into(t);
        V2::new(g.origin.x + ix as f64 * g.h, g.origin.y + iy as f64 * g.h)
    };
    Some(Line {
        pts: vec![at(t0), at(t1)],
        width: vec![width; 2],
        closed: false,
        kind: Kind::BridgeAnchor,
        overhang: 0.0,
        object: 0,
        flow: 1.0,
    })
}

/// Which surfaces an ironing pass covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IroningTarget {
    /// Every visible top skin in the stack.
    TopSurfaces,
    /// Only the highest visible top skin.
    TopmostOnly,
    /// Every solid surface, top and bottom.
    AllSolid,
}

/// Ironing passes over the visible top surface of layer `k`.
///
/// Ironing is not another skin fill: it runs after the skin has already been
/// laid, at a fraction of the flow, with the beads nearly touching, so the nozzle
/// drags across the plastic and flattens it. That is why the spacing is its own
/// number (`ironing_spacing`, a tenth of a millimetre by default) instead of the
/// skin width: a wider pass would not press anything flat.
///
/// [`IroningTarget::AllSolid`] irons every solid surface of the layer rather than
/// the visible top only, which is what PrusaSlicer's "all solid layers" option
/// means; the other two targets differ in which layer the caller runs this on.
pub fn ironing_layer(
    region: &Region,
    cache: &MaskCache,
    k: usize,
    ip: &InfillParams,
    spacing: f64,
    target: IroningTarget,
) -> Vec<Line> {
    if region.rings.is_empty() {
        return Vec::new();
    }
    let mask = if target == IroningTarget::AllSolid {
        cache.solid_bits_for(k, ip, 0.0)
    } else {
        cache.top_bits(k)
    };
    if mask.iter().all(|w| *w == 0) {
        return Vec::new();
    }
    let width = ip.solid_width();
    let angle = if k % 2 == 0 { 45.0 } else { 135.0 };
    fill_from_mask(
        cache.grid(),
        &mask,
        width,
        spacing,
        angle,
        Kind::Ironing,
        width / 4.0,
    )
}

/// Fills an arbitrary packed mask with lines, for callers that already own the
/// mask rather than asking for skin classification.
///
/// Lines are derived from the mask itself, not from a region: a support fill sits
/// *outside* the part, so clipping it to the part's outline would leave nothing.
pub fn fill_from_mask(
    grid: &SkinGrid,
    mask: &[u64],
    width: f64,
    spacing: f64,
    angle: f64,
    kind: Kind,
    step: f64,
) -> Vec<Line> {
    let g = &grid.grid;
    if !(spacing.is_finite() && spacing > 0.0) || !(width.is_finite() && width > 0.0) {
        return Vec::new();
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if (mask[id / 64] >> (id % 64)) & 1 == 0 {
                continue;
            }
            lo = lo.min(ix as f64);
            hi = hi.max(ix as f64);
            let _ = iy;
        }
    }
    if !lo.is_finite() {
        return Vec::new();
    }
    let u = V2::new(angle.to_radians().cos(), angle.to_radians().sin());
    let nv = V2::new(-u.y, u.x);
    let at = |ix: f64, iy: f64| -> V2 { V2::new(g.origin.x + ix * g.h, g.origin.y + iy * g.h) };
    let set = |p: V2| -> bool { grid.is_set(mask, p) };
    let (mut cmin, mut cmax) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut tmin, mut tmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let id = iy * g.nx + ix;
            if (mask[id / 64] >> (id % 64)) & 1 == 0 {
                continue;
            }
            let p = at(ix as f64, iy as f64);
            cmin = cmin.min(nv.dot(p));
            cmax = cmax.max(nv.dot(p));
            tmin = tmin.min(u.dot(p));
            tmax = tmax.max(u.dot(p));
        }
    }
    let mut out = Vec::new();
    let min_len = width;
    let i0 = (cmin / spacing).ceil() as i64;
    let i1 = (cmax / spacing).floor() as i64;
    for i in i0..=i1 {
        let c = i as f64 * spacing;
        let steps = (((tmax - tmin) / step).ceil() as usize).max(1);
        let point = |t: f64| nv * c + u * t;
        let mut start: Option<f64> = None;
        let mut prev = tmin;
        let mut prev_v = set(point(tmin));
        if prev_v {
            start = Some(tmin);
        }
        for j in 1..=steps {
            let t = tmin + (tmax - tmin) * j as f64 / steps as f64;
            let v = set(point(t));
            if v != prev_v {
                let (mut a, mut b) = (prev, t);
                for _ in 0..20 {
                    let mid = 0.5 * (a + b);
                    if set(point(mid)) == prev_v {
                        a = mid;
                    } else {
                        b = mid;
                    }
                }
                let edge = 0.5 * (a + b);
                if prev_v {
                    if let Some(s) = start.take() {
                        emit_span(&point, s, edge, min_len, width, kind, &mut out);
                    }
                } else {
                    start = Some(edge);
                }
            }
            prev = t;
            prev_v = v;
        }
        if prev_v {
            if let Some(s) = start.take() {
                emit_span(&point, s, tmax, min_len, width, kind, &mut out);
            }
        }
    }
    out
}

fn emit_span(
    point: &impl Fn(f64) -> V2,
    a: f64,
    b: f64,
    min_len: f64,
    width: f64,
    kind: Kind,
    out: &mut Vec<Line>,
) {
    if b - a < min_len {
        return;
    }
    let (a, b) = (a - 0.5 * width, b + 0.5 * width);
    out.push(Line {
        pts: vec![point(a), point(b)],
        width: vec![width; 2],
        closed: false,
        kind,
        overhang: 0.0,
        object: 0,
        flow: 1.0,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pattern rearranges plastic, it does not add it.
    ///
    /// The grid lays two families and every crossing is covered by both: at 50 % density
    /// that measured +15.1 % on the infill class and +4.3 % on the part, which is what
    /// `corpus/jobs.toml`'s stress job caught after six fixtures had missed it.
    ///
    /// The tight comparison is that corpus job and the sphere in scripts/test-hfw.fish,
    /// which have hundreds of lines per family. This region has a handful, so where a line
    /// lands moves the ratio by several per cent; what this catches is a pattern that adds
    /// plastic outright, which took grid to 1.20x here before the correction.
    #[test]
    fn a_multi_direction_pattern_deposits_what_one_family_does() {
        let density = 0.5;
        let material = |pattern: Pattern| {
            let mut ip = InfillParams::new(0.4);
            ip.pattern = pattern;
            ip.density = density;
            ip.top_layers = 0;
            ip.bottom_layers = 0;
            let regions = stack(8);
            let p = WallParams::new(0.4, 2);
            let cache = MaskCache::new(&regions, 0.1, 8);
            let lines = infill_layer(&regions[4], &cache, 4, 0.0, &p, &ip, None);
            lines
                .iter()
                .map(|line| line.length() * line.width[0] * line.flow)
                .sum::<f64>()
        };
        let one = material(Pattern::Rectilinear);
        let two = material(Pattern::Grid);
        assert!(one > 0.0, "no material at density {density}");
        let ratio = two / one;
        assert!(
            ratio < 1.05,
            "grid deposits {two:.1} mm3 against {one:.1} for rectilinear ({ratio:.3}x)"
        );
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
        Region::new(vec![vec![
            V2::new(x0, y0),
            V2::new(x1, y0),
            V2::new(x1, y1),
            V2::new(x0, y1),
        ]])
    }

    fn stack(n: usize) -> Vec<Region> {
        (0..n).map(|_| square(0.0, 0.0, 20.0, 20.0)).collect()
    }

    /// Discs of radius \`10.0 - 0.3 k\` on a 20 mm pitch: a cone whose boundary
    /// recedes 0.3 mm per layer, which at 0.2 mm layers is a slope of 1.5.
    fn cone(n: usize) -> Vec<Region> {
        shallow_cone(n, 0.3)
    }

    /// The same cone with the boundary receding `step` millimetres per layer.
    fn shallow_cone(n: usize, step: f64) -> Vec<Region> {
        (0..n)
            .map(|k| {
                let r = 10.0 - step * k as f64;
                let ring = (0..180)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 180.0;
                        V2::new(20.0 + r * a.cos(), 20.0 + r * a.sin())
                    })
                    .collect();
                Region::new(vec![ring])
            })
            .collect()
    }

    /// A body's shell band comes from that body's own recession.
    ///
    /// The bug this pins: the band was read from the whole layer's area and perimeter, so
    /// a small island shrinking beside a cube gave the *cube* a band — 8672 cells of skin it
    /// had not earned, on every layer of the island's taper (docs/BUGS.md, "a plate is not the
    /// sum of its objects"). On a single-object layer the old and new code agree by
    /// construction, which is why only a plate showed it.
    /// A layer that arrives with an empty ring must not panic.
    ///
    /// The Benchy does this: its first layer grazed the plane and left a contour with no
    /// points, and `bodies` probed `rings[0][0]` on it. The engine reported it as a planning
    /// worker panic, which is why the plate is photographed as well as sliced.
    #[test]
    fn an_empty_ring_is_dropped_instead_of_panicking() {
        let square = vec![
            V2::new(0.0, 0.0),
            V2::new(10.0, 0.0),
            V2::new(10.0, 10.0),
            V2::new(0.0, 10.0),
        ];
        let region = Region::new(vec![Vec::new(), square, Vec::new()]);
        let parts = bodies(&region);
        assert_eq!(parts.len(), 1, "one body, and the empty rings are not one");
        assert!(
            (parts[0].area() - 100.0).abs() < 1e-6,
            "the square is intact"
        );
    }

    /// A bridge needs a gap to cross; a one-bead ring does not have one.
    ///
    /// This pins the *arithmetic* the classifier now uses, not the classifier: on a 150-layer
    /// sphere the change takes the tagged layers from 82 to exactly the two both references
    /// produce, and that was measured with `/tmp/countb.py` against the kept G-code, not here.
    /// The separation has no shape-dependent constant - half a bead for the ring, half the
    /// span for a plate - and the second assertion shows the chosen threshold sits between
    /// the two rather than on top of one of them.
    #[test]
    fn a_one_bead_ring_has_no_span_and_a_plate_has_one() {
        let w = 0.4;
        let square = Region::new(vec![vec![
            V2::new(0.0, 0.0),
            V2::new(20.0, 0.0),
            V2::new(20.0, 20.0),
            V2::new(0.0, 20.0),
        ]]);
        let regions = vec![square.clone()];
        let grid = SkinGrid::new(&regions, 0.1);
        let plate = grid.packed(&square);
        let plate_depth = interior_depth(&plate, &grid.grid);
        assert!(
            plate_depth > 1.5 * w,
            "a 20 mm plate spans: depth {plate_depth}"
        );
        let outer = grid.packed(&square);
        let inner = grid.packed(&hfw_walls::offset_region(&square, -w, 0.05));
        let ring: Vec<u64> = outer.iter().zip(&inner).map(|(o, i)| o & !*i).collect();
        let ring_depth = interior_depth(&ring, &grid.grid);
        assert!(
            ring_depth < 1.5 * w,
            "a one-bead ring must not span, got depth {ring_depth}"
        );
        // And the separation is real: at 0.75 beads the ring *did* pass (that was the first
        // attempt, and a sphere still tagged 36 layers), so the two thresholds straddle it.
        assert!(
            ring_depth >= 0.75 * w - 1e-9,
            "the ring sat above the old threshold, got {ring_depth}"
        );
    }

    /// A support under a plate is not the plate receding, and a body that ends is
    /// not a body that shrank to nothing.
    ///
    /// `band_for` matched "the same body on the layer below" by bounding-box overlap,
    /// so `overhang_span`'s 56x20 slab matched one of the 8x20 legs it sits on: 14 % of
    /// the plate's area read as an 86 % recession and earned a 4.8 mm solid shell band
    /// round the whole plate on z = 12.2..12.8 (docs/BUGS.md, B-9). A body with no
    /// counterpart on the other layer read as a zero-area body and earned the same kind
    /// of band at a tip.
    #[test]
    fn a_support_below_a_plate_does_not_give_it_a_shell_band() {
        let legs = || {
            let mut rings = square(0.0, 0.0, 2.0, 20.0).rings;
            rings.extend(square(38.0, 0.0, 40.0, 20.0).rings);
            Region::new(rings)
        };
        let mut regions: Vec<Region> = (0..6).map(|_| legs()).collect();
        regions.extend((0..6).map(|_| square(0.0, 0.0, 40.0, 20.0)));
        let cache = MaskCache::new(&regions, 0.1, 12);
        let plate = bodies(&regions[6]).remove(0);
        assert_eq!(
            cache.band_for(6, &plate, 5, 4, 0.2, 0.4),
            0.0,
            "a plate resting on two legs is not a plate that receded by 86 %"
        );
        // The legs themselves are vertical and have no band either.
        let leg = bodies(&regions[2]).remove(0);
        assert_eq!(
            cache.band_for(2, &leg, 5, 4, 0.2, 0.4),
            0.0,
            "a vertical leg recedes by nothing"
        );
    }

    #[test]
    fn a_neighbour_shrinking_does_not_give_the_other_body_a_shell_band() {
        let square = |x: f64, y: f64, side: f64| {
            Region::new(vec![vec![
                V2::new(x, y),
                V2::new(x + side, y),
                V2::new(x + side, y + side),
                V2::new(x, y + side),
            ]])
        };
        // A cube that does not change, and an island beside it that recedes a
        // millimetre a layer. A step would be a different question: a body that skips a
        // layer has no recession to measure, and `band_for` now says so.
        let regions: Vec<Region> = (0..12)
            .map(|k| {
                let island = 20.0 - k as f64;
                let mut rings = square(0.0, 0.0, 10.0).rings;
                rings.extend(square(30.0, 0.0, island).rings);
                Region::new(rings)
            })
            .collect();
        let cache = MaskCache::new(&regions, 0.1, 12);
        let mut parts = bodies(&regions[5]).into_iter();
        let (cube, island) = (
            parts.next().expect("the cube"),
            parts.next().expect("the island"),
        );
        assert_eq!(
            cache.band_for(5, &cube, 5, 0, 0.2, 0.4),
            0.0,
            "the cube is vertical: its own cross-section never changes"
        );
        assert!(
            cache.band_for(5, &island, 5, 0, 0.2, 0.4) > 0.0,
            "the island is the one that recedes, and it keeps its own band"
        );
        let block = cache.solid_bits_shell(5, 5, 0, 0.2, 0.4, 0.0);
        // Nothing of the cube's interior may be solid: its cells sit at x < 10, and the
        // island's at x > 20.
        let grid = cache.grid().grid;
        let inside_cube = |i: usize| {
            let (ix, iy) = (i % grid.nx, i / grid.nx);
            let (x, y) = (
                grid.origin.x + (ix as f64 + 0.5) * grid.h,
                grid.origin.y + (iy as f64 + 0.5) * grid.h,
            );
            (1.0..9.0).contains(&x) && (1.0..9.0).contains(&y)
        };
        let solid_inside: u32 = block
            .iter()
            .enumerate()
            .map(|(w, word)| {
                (0..64)
                    .filter(|bit| word >> bit & 1 == 1 && inside_cube(w * 64 + bit))
                    .count() as u32
            })
            .sum();
        assert_eq!(
            solid_inside, 0,
            "the island's taper put {solid_inside} cells of skin inside a cube that has none"
        );
    }

    /// A span is anchored on two sides; a cantilever is anchored on one.
    ///
    /// The thick bridge bead is applied where `anchored_both_sides` keeps the region, so this is the
    /// rule that decides whether a printed bridge spans or sags (docs/BUGS.md, B-4). A plate over a
    /// gap between two supports is a bridge; the underside of a cantilever, with material under only
    /// its inboard edge, is an overhang and the references print it at one layer.
    #[test]
    fn a_span_is_anchored_both_sides_and_a_cantilever_is_not() {
        let square = |x: f64, y: f64, w: f64, h: f64| {
            Region::new(vec![vec![
                V2::new(x, y),
                V2::new(x + w, y),
                V2::new(x + w, y + h),
                V2::new(x, y + h),
            ]])
        };
        // The unsupported part is the gap between two supports; the supports themselves are below it
        // and sit just outside its box.
        let gap = square(4.0, 0.0, 12.0, 6.0);
        let left = square(0.0, 0.0, 4.0, 6.0);
        let right = square(16.0, 0.0, 4.0, 6.0);
        let grid = SkinGrid::new(&[gap.clone(), left.clone(), right.clone()], 0.2);
        let mask = grid.packed(&gap);
        let both = grid.packed(&left);
        let right_bits = grid.packed(&right);
        let two_sides: Vec<u64> = both.iter().zip(&right_bits).map(|(a, b)| a | b).collect();
        let one_side = both.clone();
        assert!(
            anchored_both_sides(&mask, &two_sides, &grid.grid)
                .iter()
                .any(|w| *w != 0),
            "a plate between two supports is a span"
        );
        assert!(
            !anchored_both_sides(&mask, &one_side, &grid.grid)
                .iter()
                .any(|w| *w != 0),
            "a plate with material under one edge only is a cantilever"
        );
    }

    /// A band is filled *along* itself, not across it.
    ///
    /// Filling a one-bead ring with the layer's rectilinear family loses the curved end
    /// gap of every chord: measured on a sphere, 9-18 % of the ring, which was most of
    /// that model's skin deficit (`docs/BUGS.md`, the skin entry). A loop that runs along
    /// the band is the ring itself, and its length is the circumference it sits on.
    #[test]
    fn the_vertical_shell_band_is_filled_along_itself() {
        let regions = cone(20);
        let cache = MaskCache::new(&regions, 0.1, 20);
        let ip = InfillParams::new(0.4);
        let p = WallParams::new(0.4, 3);
        let start = ip.skin_offset(&p);
        let lines = cache.shell_lines(5, &ip, start, 0.4);
        assert!(!lines.is_empty(), "the cone earns a band");
        // Filling a mask with lines one bead apart puts down `area / width` of path whatever
        // direction they run in. Chords across a thin ring only reach 87-91 % of it, because
        // the strip under each line is a rectangle and the ring's ends are curved; a loop
        // along the ring is the whole path. 92 % separates the two.
        let area: f64 = cache
            .shell_bits(5, &ip, start)
            .iter()
            .map(|word| word.count_ones() as f64)
            .sum::<f64>()
            * 0.1
            * 0.1;
        let want = area / 0.4;
        let got: f64 = lines.iter().map(|line| line.length()).sum();
        assert!(
            got >= 0.92 * want,
            "the band's path is {got:.1} mm; its area holds {want:.1} mm at one bead wide"
        );
    }

    /// The band is laid while it is still narrower than one bead.
    ///
    /// A band three quarters of a bead wide is a ring the reference prints, not a sliver
    /// it skips: it lays one bead of the nominal width, and its cone sweep puts the last
    /// dropped band at 0.77 of the width. `floor(recession / width)` is still zero
    /// there, so the old rule laid nothing at all on every layer of a sphere whose
    /// recession never reaches a bead, which is the nine layers of skin both references
    /// print and this engine did not (`docs/BUGS.md`, the skin entry).
    #[test]
    fn a_band_under_one_bead_wide_is_still_laid() {
        let ip = InfillParams::new(0.4);
        // A recession of 0.25 mm over the five-layer window is dropped; 0.36 mm is one bead.
        for (step, want) in [(0.05, 0.0), (0.07, 0.4)] {
            let regions = shallow_cone(20, step);
            let cache = MaskCache::new(&regions, 0.1, 20);
            let body = bodies(&regions[5]).remove(0);
            let band = cache.band_for(5, &body, 5, 0, 0.2, ip.width);
            assert!(
                (band - want).abs() < 1e-9,
                "a boundary receding {step:.2} mm a layer gives a band of {band} mm, wanted {want:?} mm"
            );
        }
    }

    #[test]
    fn the_vertical_shell_band_is_whole_beads_of_a_perpendicular_skin() {
        let regions = cone(20);
        let cache = MaskCache::new(&regions, 0.1, 20);
        let body = bodies(&regions[5]).remove(0);
        let top = cache.band_for(5, &body, 5, 0, 0.2, 0.4);
        let bottom = cache.band_for(5, &body, 0, 4, 0.2, 0.4);
        // Whole beads, both sides, and five layers reach further than four.
        for band in [top, bottom] {
            let beads = band / 0.4;
            assert!(
                (beads - beads.round()).abs() < 1e-9,
                "the band is laid as whole beads, got {band} mm"
            );
        }
        assert!(top > 0.0, "a cone of slope 1.5 needs skin");
        assert!(top >= bottom, "5 layers of skin reach at least as far as 4");
    }

    #[test]
    fn solid_skin_laps_the_shell_by_the_bead_groove_and_honors_zero() {
        let mut ip = InfillParams::new(0.4);
        let p = WallParams::new(0.4, 2);
        let groove = 0.2 * (1.0 - std::f64::consts::FRAC_PI_4);
        assert!((ip.skin_offset(&p) - (p.thick_radius() - groove)).abs() < 1e-9);
        ip.skin_overlap = 0.05;
        assert!((ip.skin_offset(&p) - (p.thick_radius() - 0.05)).abs() < 1e-9);
        ip.skin_overlap = 0.0;
        assert!((ip.skin_offset(&p) - p.thick_radius()).abs() < 1e-9);
    }

    #[test]
    fn solid_skin_rows_overlap_by_the_bead_groove() {
        let ip = InfillParams::new(0.4);
        let expected = 0.4 - 0.2 * (1.0 - std::f64::consts::FRAC_PI_4);
        assert!((ip.solid_spacing(0.4) - expected).abs() < 1e-12);
        assert!(ip.solid_spacing(0.4) < 0.4);
        let mut scaled = ip;
        scaled.layer_height = 0.4;
        assert!(scaled.solid_spacing(0.4) <= ip.solid_spacing(0.4));
    }

    /// The small-island threshold is a *size*, and it is stated in this engine's units.
    ///
    /// The dialect's 70 mm2 is measured at the perimeter's edge; this engine's area is
    /// measured at the fillable region, half a bead minus the overlap further in, so the
    /// same body leaves less area here and the same number would fill a larger island
    /// solid. A 10 x 10 pillar in a bore sat exactly between the two and printed solid
    /// where both references leave it sparse (docs/BUGS.md, B-3; DECISION-27).
    #[test]
    fn the_small_island_threshold_is_a_size_stated_in_this_engines_units() {
        let ip = InfillParams::new(0.4);
        let p = WallParams::new(0.4, 2);
        let inset = ip.inner_offset(&p);
        assert!(
            (inset - 0.917079632679).abs() < 1e-9,
            "the fillable inset moved to {inset}, so the conversion below is stale"
        );
        // The reference's widest solid island, carried through both insets.
        let dialect = 70.0_f64;
        let widest = dialect.sqrt() + 2.0 * 0.80;
        let ours = (widest - 2.0 * inset).powi(2);
        assert!(
            (ours - ip.solid_below_area).abs() < 0.01,
            "the threshold is {} mm2, but the same size here is {ours:.2} mm2",
            ip.solid_below_area
        );
        // And the fixture's pillar sits just above it, which is the whole point.
        assert!(
            (10.0 - 2.0 * inset).powi(2) > ip.solid_below_area,
            "a 10 x 10 body must stay sparse"
        );
    }

    #[test]
    fn the_vertical_shell_band_vanishes_on_a_vertical_wall() {
        let regions: Vec<Region> = (0..20)
            .map(|_| {
                let ring = (0..180)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 180.0;
                        V2::new(20.0 + 10.0 * a.cos(), 20.0 + 10.0 * a.sin())
                    })
                    .collect();
                Region::new(vec![ring])
            })
            .collect();
        let cache = MaskCache::new(&regions, 0.1, 20);
        let body = bodies(&regions[10]).remove(0);
        assert_eq!(
            cache.band_for(10, &body, 5, 4, 0.2, 0.4),
            0.0,
            "a wall that does not recede needs no skin, which is the equator of a sphere"
        );
    }

    #[test]
    fn enabled_marks_the_ring_that_partial_leaves_sparse() {
        let regions = cone(20);
        let cache = MaskCache::new(&regions, 0.1, 20);
        let k = 5;
        let r = 10.0 - 0.3 * k as f64;
        // 2.0 mm inside the boundary: deeper than the column test reaches (it
        // stops 1.5 mm in, where the fifth layer above runs out) and inside the
        // 1.2 mm band that starts behind the shell.
        let probe = V2::new(20.0 + r - 2.0, 20.0);
        let mut ip = InfillParams::new(0.4);
        ip.top_layers = 5;
        ip.bottom_layers = 4;
        ip.layer_height = 0.2;
        ip.vertical_shell = VerticalShell::Partial;
        let partial = cache.solid_bits_for(k, &ip, 1.2);
        ip.vertical_shell = VerticalShell::Enabled;
        let enabled = cache.solid_bits_for(k, &ip, 1.2);
        assert!(
            cache.grid().is_set(&enabled, probe),
            "the enabled shell lays a bead inside the perimeters"
        );
        assert!(
            !cache.grid().is_set(&partial, probe),
            "partial leaves it sparse, which is why the sphere was 11 % light"
        );
    }

    #[test]
    fn every_pattern_covers_its_own_directions_and_no_others() {
        let cases: [(Pattern, Vec<f64>, Vec<f64>); 4] = [
            (Pattern::Rectilinear, vec![45.0], vec![135.0]),
            (Pattern::Line, vec![45.0], vec![45.0]),
            (Pattern::Grid, vec![45.0, 135.0], vec![45.0, 135.0]),
            (
                Pattern::Triangle,
                vec![45.0, 105.0, 165.0],
                vec![135.0, 195.0, 255.0],
            ),
        ];
        for (pattern, even, odd) in cases {
            let mut ip = InfillParams::new(0.4);
            ip.pattern = pattern;
            ip.density = 0.2;
            assert_eq!(ip.sparse_angles(0), even, "{pattern:?} on layer 0");
            assert_eq!(ip.sparse_angles(1), odd, "{pattern:?} on layer 1");
            assert_eq!(
                ip.sparse_angles(2),
                ip.sparse_angles(0),
                "{pattern:?} repeats every two layers"
            );
        }
    }

    #[test]
    fn cubic_walks_four_directions_before_it_repeats() {
        let mut ip = InfillParams::new(0.4);
        ip.pattern = Pattern::Cubic;
        let seen: Vec<f64> = (0..4).flat_map(|k| ip.sparse_angles(k)).collect();
        assert_eq!(seen, vec![45.0, 90.0, 135.0, 180.0]);
        assert_eq!(ip.sparse_angles(4), ip.sparse_angles(0));
    }

    fn new_pattern_layer(pattern: Pattern, k: usize) -> Vec<Line> {
        let regions = stack(k + 6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.pattern = pattern;
        ip.density = 0.15;
        ip.anchor = 0.0;
        infill_layer(&regions[k], &cache, k, 0.1 * k as f64, &p, &ip, None)
            .into_iter()
            .filter(|line| line.kind == Kind::Infill)
            .collect()
    }

    #[test]
    fn honeycomb_draws_three_directions_of_hexagon_side() {
        let lines = new_pattern_layer(Pattern::Honeycomb, 10);
        assert!(!lines.is_empty(), "the lattice drew nothing");
        let mut angles: Vec<i64> = lines
            .iter()
            .map(|line| {
                let d = line.pts[line.pts.len() - 1] - line.pts[0];
                ((d.y.atan2(d.x).to_degrees().rem_euclid(180.0)).round() as i64) % 180
            })
            .collect();
        angles.sort_unstable();
        angles.dedup();
        assert_eq!(
            angles,
            vec![0, 60, 120],
            "a hexagon has three side directions"
        );
    }

    #[test]
    fn zigzag_joins_scanlines_instead_of_lifting_between_them() {
        let straight = new_pattern_layer(Pattern::Rectilinear, 10);
        let zigzag = new_pattern_layer(Pattern::ZigZag, 10);
        assert!(!straight.is_empty() && !zigzag.is_empty());
        assert!(
            zigzag.len() < straight.len(),
            "{} zig-zag paths against {} straight ones",
            zigzag.len(),
            straight.len()
        );
        assert!(
            zigzag.iter().any(|line| line.pts.len() > 2),
            "no path crossed to a second line"
        );
    }

    #[test]
    fn concentric_fills_the_interior_with_closed_loops() {
        let loops = new_pattern_layer(Pattern::Concentric, 10);
        assert!(!loops.is_empty(), "no concentric loop was traced");
        assert!(
            loops.iter().filter(|line| line.closed).count() > 0,
            "every loop came back open"
        );
    }

    #[test]
    fn fill_angle_turns_every_pattern_and_alternates_by_ninety() {
        for pattern in [
            Pattern::Rectilinear,
            Pattern::Line,
            Pattern::Grid,
            Pattern::Triangle,
            Pattern::Cubic,
        ] {
            let mut ip = InfillParams::new(0.4);
            ip.pattern = pattern;
            let straight = (0..4)
                .flat_map(|k| ip.sparse_angles(k))
                .collect::<Vec<f64>>();
            ip.fill_angle = 20.0;
            let turned = (0..4)
                .flat_map(|k| ip.sparse_angles(k))
                .collect::<Vec<f64>>();
            let shift = 20.0 - 45.0;
            for (a, b) in straight.iter().zip(turned.iter()) {
                assert!((b - a - shift).abs() < 1e-9, "{pattern:?}: {a} -> {b}");
            }
        }
    }

    /// Every sparse pattern has to fill the requested fraction of the layer.
    ///
    /// That is the invariant, and it is a coverage rather than a spacing: several
    /// families share the layer between them, and the bead each one lays is the thin
    /// one the references carry. Comparing spacings instead is what this test used to
    /// do, and it cannot see the bead at all - a pattern at the wrong bead with a
    /// spacing to match would pass it.
    #[test]
    fn every_sparse_pattern_fills_the_requested_fraction() {
        let mut reference = InfillParams::new(0.4);
        reference.density = 0.2;
        reference.pattern = Pattern::Rectilinear;
        for pattern in [
            Pattern::Line,
            Pattern::Rectilinear,
            Pattern::Grid,
            Pattern::CrossHatch,
            Pattern::Triangle,
            Pattern::Cubic,
            Pattern::ZigZag,
        ] {
            let mut ip = reference;
            ip.pattern = pattern;
            let spacing = ip.sparse_spacing();
            let families = ip.sparse_angles(0).len() as f64;
            assert!(families >= 1.0, "{pattern:?} lays no family");
            let coverage = families * ip.sparse_bead() / spacing;
            // One family fills the density. Several share the crossings, so they fill the
            // density times the bead share - the references' own relationship: their grid
            // sits 1-2 % below their rectilinear at both densities measured, and this is
            // where that comes from.
            let wanted = if families > 1.0 {
                ip.density * ip.sparse_bead() / ip.width
            } else {
                ip.density
            };
            assert!(
                (coverage - wanted).abs() < 0.005,
                "{pattern:?} covers {coverage:.3} of the layer where {wanted:.3} is wanted"
            );
            assert_eq!(ip.sparse_bead(), reference.sparse_bead());
        }
    }

    #[test]
    fn infill_stays_inside_the_region() {
        let regions = stack(1);
        let cache = MaskCache::new(&regions, 0.1, 1);
        let p = WallParams::new(0.4, 3);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.5;
        let lines = infill_layer(&regions[0], &cache, 0, 0.0, &p, &ip, None);
        assert!(!lines.is_empty());
        for l in &lines {
            for pt in &l.pts {
                assert!(
                    regions[0].contains(*pt)
                        || pt.x.min(pt.y) < 1e-6
                        || (20.0 - pt.x.max(pt.y)) < 1e-6,
                    "line vertex {pt:?} left the part"
                );
            }
        }
    }

    fn spanned_plate(legs: usize, plate: usize) -> Vec<Region> {
        let mut regions: Vec<Region> = (0..legs)
            .map(|_| {
                let mut r = square(0.0, 0.0, 10.0, 20.0);
                r.rings.extend(square(30.0, 0.0, 40.0, 20.0).rings.clone());
                r
            })
            .collect();
        regions.extend((0..plate).map(|_| square(0.0, 0.0, 40.0, 20.0)));
        regions
    }

    #[test]
    fn sparse_infill_never_prints_over_air() {
        let regions = spanned_plate(5, 6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.5;
        let k = 5;
        let lines = infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None);

        let in_gap = |pt: V2| pt.x > 11.0 && pt.x < 29.0;
        let sparse: Vec<&Line> = lines.iter().filter(|l| l.kind == Kind::Infill).collect();
        assert!(
            !sparse.is_empty(),
            "the leg tops still need sparse infill to prove the gap check bites"
        );
        for line in sparse {
            assert!(
                !line.pts.iter().any(|pt| in_gap(*pt)),
                "sparse infill {line:?} was laid across the unsupported gap"
            );
        }
        assert!(
            lines.iter().any(|l| l.kind == Kind::Bridge),
            "the gap should still be bridged"
        );
    }

    #[test]
    fn the_anchor_caps_how_far_infill_reaches_into_the_shell() {
        let regions = spanned_plate(5, 6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let k = 5;
        let span = |anchor: f64| -> f64 {
            // The shell is pinned: this measures the anchor, and `Enabled` now lays
            // a band that takes cells off the sparse fill, which would make the
            // four anchors indistinguishable instead of comparable.
            let ip = InfillParams {
                density: 0.5,
                anchor,
                vertical_shell: VerticalShell::Partial,
                ..InfillParams::new(0.4)
            };
            let lines = infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None);
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for line in lines.iter().filter(|l| l.kind == Kind::Infill) {
                for pt in &line.pts {
                    lo = lo.min(pt.x);
                    hi = hi.max(pt.x);
                }
            }
            if lo.is_finite() && hi.is_finite() {
                hi - lo
            } else {
                0.0
            }
        };
        let spans = [span(0.0), span(0.03), span(0.1), span(2.0)];
        assert!(
            spans.iter().all(|s| *s > 0.0),
            "the fixture produced no sparse infill to measure"
        );
        for pair in spans.windows(2) {
            assert!(
                pair[1] > pair[0],
                "a longer anchor did not reach further: {spans:?}"
            );
        }
        // Each end may reach half a bead, so the span may grow by one bead and no more.
        let growth = spans[3] - spans[0];
        assert!(
            growth <= 2.0 * 0.5 * 0.4 + 1e-6,
            "a 2 mm anchor grew the fill by {growth} mm; the cap is half a bead per end"
        );
    }

    /// A skin line is not anchored: `infill_anchor` is a sparse-fill setting.
    ///
    /// Applying it to skin pushed every top and bottom line up to two bead widths into
    /// the shell, which is the overlap the application sees in the preview (HR-3). On the
    /// Benchy it added 237 mm3 to the skin class and made 48 % of solid beads overlap a
    /// wall by more than 0.06 mm; without it the class is 2718 against the reference
    /// mean's 2707 (docs/BUGS.md B-10).
    #[test]
    fn a_solid_skin_is_not_anchored() {
        let regions = stack(8);
        let cache = MaskCache::new(&regions, 0.1, 8);
        let p = WallParams::new(0.4, 2);
        let k = 7;
        let span = |anchor: f64| -> f64 {
            let ip = InfillParams {
                anchor,
                anchor_max: 50.0,
                top_layers: 2,
                bottom_layers: 1,
                vertical_shell: VerticalShell::Partial,
                ..InfillParams::new(0.4)
            };
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for line in infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None) {
                if !matches!(line.kind, Kind::Solid | Kind::TopSolid) {
                    continue;
                }
                for pt in &line.pts {
                    lo = lo.min(pt.x);
                    hi = hi.max(pt.x);
                }
            }
            hi - lo
        };
        let (none, long) = (span(0.0), span(2.0));
        assert!(none > 0.0, "the fixture produced no skin to measure");
        assert!(
            (long - none).abs() < 1e-9,
            "the anchor moved a skin line: {none} mm without, {long} mm with"
        );
    }

    #[test]
    fn a_zero_anchor_leaves_infill_ending_at_the_shell() {
        let ip = InfillParams {
            anchor: 0.0,
            anchor_max: 50.0,
            ..InfillParams::new(0.4)
        };
        assert_eq!(ip.anchor_length(), 0.0);
        let capped = InfillParams {
            anchor: 8.0,
            anchor_max: 3.0,
            ..InfillParams::new(0.4)
        };
        assert_eq!(capped.anchor_length(), 3.0);
    }

    #[test]
    fn cross_hatch_puts_crossing_strands_before_the_fill() {
        let regions = spanned_plate(5, 6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.bridge.cross_hatch = true;
        let k = 5;
        let lines = infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None);
        let anchors: Vec<&Line> = lines
            .iter()
            .filter(|l| l.kind == Kind::BridgeAnchor)
            .collect();
        assert_eq!(anchors.len(), 2, "one gap takes two crossing strands");
        let (a, b) = (anchors[0], anchors[1]);
        let slope = |l: &Line| (l.pts[1].y - l.pts[0].y) / (l.pts[1].x - l.pts[0].x).max(1e-9);
        assert!(
            slope(a).signum() != slope(b).signum(),
            "the two strands must cross, not run parallel"
        );
        for l in [a, b] {
            assert!(
                l.pts.iter().all(|pt| pt.x > 9.0 && pt.x < 31.0),
                "an anchor strand left the gap: {l:?}"
            );
            assert!(
                l.pts[0].dist(l.pts[1]) > 15.0,
                "an anchor strand is shorter than the gap it spans"
            );
        }
    }

    #[test]
    fn a_sloping_stack_grows_its_shell_under_each_exposed_band() {
        let regions: Vec<Region> = (0..40)
            .map(|k| {
                let r = 18.0 - 0.4 * k as f64;
                let ring: Vec<V2> = (0..128)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 128.0;
                        V2::new(20.0 + r * a.cos(), 20.0 + r * a.sin())
                    })
                    .collect();
                Region::new(vec![ring])
            })
            .collect();
        let cache = MaskCache::new(&regions, 0.1, 12);
        let ip = InfillParams::new(0.4);
        let mut solid_layers = 0;
        for k in 0..20 {
            let solid = cache.solid_bits(k, ip.top_layers, ip.bottom_layers);
            if cache.grid().is_set(&solid, V2::new(20.0 + 16.0, 20.0)) {
                solid_layers += 1;
            }
        }
        assert!(
            solid_layers >= 5,
            "a disc 16 mm out of a section that shrinks 0.4 mm a layer sits inside the \
             shell under the exposed slope, so it is solid: {solid_layers} of 20 layers say so"
        );
    }

    #[test]
    fn a_thin_part_is_solid_throughout() {
        let regions = stack(6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let ip = InfillParams::new(0.4);
        let centre = V2::new(10.0, 10.0);
        for k in 0..6 {
            let (win_top, win_bottom) = ip.window();
            let solid = cache.solid_bits(k, win_top, win_bottom);
            assert!(
                cache.grid().is_set(&solid, centre),
                "layer {k} of a 6-layer part should be solid at the centre"
            );
        }
    }

    #[test]
    fn the_interior_of_a_tall_part_stays_sparse() {
        let regions = stack(30);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let ip = InfillParams::new(0.4);
        let centre = V2::new(10.0, 10.0);
        let middle = cache.solid_bits(15, ip.top_layers, ip.bottom_layers);
        assert!(
            !cache.grid().is_set(&middle, centre),
            "the middle of a tall part must not be solid"
        );
        let bottom = cache.solid_bits(0, ip.top_layers, ip.bottom_layers);
        assert!(
            cache.grid().is_set(&bottom, centre),
            "the first layer is always a bottom skin"
        );
        let top = cache.solid_bits(29, ip.top_layers, ip.bottom_layers);
        assert!(
            cache.grid().is_set(&top, centre),
            "the last layer is always a top skin"
        );
    }

    #[test]
    fn solid_lines_on_the_top_skin_are_marked_as_top_surface() {
        let regions = stack(8);
        let cache = MaskCache::new(&regions, 0.1, 8);
        let p = WallParams::new(0.4, 3);
        let mut ip = InfillParams::new(0.4);
        ip.top_layers = 2;
        ip.bottom_layers = 1;
        ip.density = 0.4;
        let (mut top, mut plain) = (0usize, 0usize);
        for (k, region) in regions.iter().enumerate() {
            for line in infill_layer(region, &cache, k, 0.0, &p, &ip, None) {
                match line.kind {
                    Kind::TopSolid => top += 1,
                    Kind::Solid => plain += 1,
                    _ => {}
                }
            }
        }
        assert!(top > 0, "no top-surface lines were marked");
        assert!(plain > 0, "every solid line was marked as top surface");
    }

    #[test]
    fn mask_cache_reuses_slots_without_losing_answers() {
        let regions = stack(20);
        let small = MaskCache::new(&regions, 0.1, 3);
        let large = MaskCache::new(&regions, 0.1, 40);
        for k in 0..20 {
            assert_eq!(
                small.solid_bits(k, 2, 2),
                large.solid_bits(k, 2, 2),
                "layer {k} disagreed between cache sizes"
            );
        }
    }

    fn curve_layer(pattern: Pattern, k: usize, z: f64) -> Vec<Line> {
        let regions = stack(k + 6);
        let cache = MaskCache::new(&regions, 0.1, 3);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.pattern = pattern;
        ip.density = 0.15;
        infill_layer(&regions[0], &cache, k, z, &p, &ip, None)
            .into_iter()
            .filter(|l| l.kind == Kind::Infill)
            .collect()
    }

    fn crossings(lines: &[Line], y: f64) -> Vec<f64> {
        let mut out = Vec::new();
        for line in lines {
            for pair in line.pts.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if (a.y - y) * (b.y - y) < 0.0 {
                    let t = (y - a.y) / (b.y - a.y);
                    out.push(a.x + (b.x - a.x) * t);
                }
            }
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out
    }

    fn pitch(xs: &[f64]) -> Vec<f64> {
        xs.windows(2)
            .map(|w| w[1] - w[0])
            .filter(|d| *d > 0.3)
            .collect()
    }

    #[test]
    fn the_gyroid_cell_follows_the_width_and_the_density() {
        let mut ip = InfillParams::new(0.4);
        ip.pattern = Pattern::Gyroid;
        ip.density = 0.15;
        let expected = std::f64::consts::TAU * 0.4 / (0.15 * 2.44);
        assert!((ip.pattern_cell().unwrap() - expected).abs() < 1e-9);
        ip.width = 0.6;
        assert!(
            ip.pattern_cell().unwrap() > expected,
            "a wider bead opens the cell"
        );
        ip.width = 0.4;
        ip.density = 0.3;
        assert!(
            ip.pattern_cell().unwrap() < expected,
            "twice the density halves the cell"
        );
    }

    #[test]
    fn the_honeycomb_module_follows_the_density() {
        let mut ip = InfillParams::new(0.4);
        ip.pattern = Pattern::Honeycomb3D;
        ip.density = 0.2;
        assert!((ip.pattern_cell().unwrap() - 4.0).abs() < 1e-9);
    }

    #[test]
    fn curved_patterns_lay_plastic_at_the_requested_density() {
        for pattern in [Pattern::Gyroid, Pattern::Honeycomb3D] {
            let lines = curve_layer(pattern, 30, 6.2);
            assert!(!lines.is_empty(), "{pattern:?} printed nothing");
            let length: f64 = lines
                .iter()
                .flat_map(|l| l.pts.windows(2))
                .map(|w| w[0].dist(w[1]))
                .sum();
            let coverage = length * 0.4 / 326.0;
            assert!(
                coverage > 0.1 && coverage < 0.35,
                "{pattern:?} covers {coverage:.3} of the free area at 15% density"
            );
        }
    }

    #[test]
    fn curved_paths_stay_out_of_the_shell() {
        for pattern in [Pattern::Gyroid, Pattern::Honeycomb3D] {
            let lines = curve_layer(pattern, 30, 6.2);
            let (mut total, mut in_shell) = (0usize, 0usize);
            for line in &lines {
                for pt in &line.pts {
                    assert!(
                        pt.x > 0.0 && pt.x < 20.0 && pt.y > 0.0 && pt.y < 20.0,
                        "{pattern:?} put a point at {pt:?}, outside the part"
                    );
                    total += 1;
                    if pt.x < 0.96 || pt.y < 0.96 || pt.x > 19.04 || pt.y > 19.04 {
                        in_shell += 1;
                    }
                }
            }
            assert!(total > 100, "{pattern:?} printed too little to judge");
            assert!(
                in_shell * 20 < total,
                "{pattern:?} left {in_shell} of {total} points inside the shell, more than the anchored ends"
            );
        }
    }

    #[test]
    fn curved_paths_are_curves_not_straight_lines() {
        for pattern in [Pattern::Gyroid, Pattern::Honeycomb3D] {
            let lines = curve_layer(pattern, 30, 6.2);
            let bends = lines
                .iter()
                .filter(|l| l.pts.len() > 2)
                .filter(|l| {
                    let straight = l.pts[0].dist(*l.pts.last().unwrap());
                    let walked: f64 = l.pts.windows(2).map(|w| w[0].dist(w[1])).sum();
                    walked > straight * 1.02
                })
                .count();
            assert!(bends > 4, "{pattern:?} only bent {bends} paths");
        }
    }

    #[test]
    fn consecutive_gyroid_layers_do_not_line_up() {
        let a = curve_layer(Pattern::Gyroid, 30, 6.0);
        let b = curve_layer(Pattern::Gyroid, 31, 6.2);
        let pa = pitch(&crossings(&a, 10.0));
        let pb = pitch(&crossings(&b, 10.0));
        assert!(
            !pa.is_empty() && !pb.is_empty(),
            "a layer has no strands to compare"
        );
        let moved = pa.iter().any(|d| pb.iter().all(|e| (e - d).abs() > 0.05));
        assert!(
            moved || (pa.len() != pb.len()),
            "the gyroid landed in the same place on both layers, so it is not following z"
        );
    }

    #[test]
    fn the_honeycomb_alternates_rows_and_columns() {
        let even = curve_layer(Pattern::Honeycomb3D, 30, 6.0);
        let odd = curve_layer(Pattern::Honeycomb3D, 31, 6.2);
        let spread = |lines: &[Line], axis: bool| -> f64 {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for line in lines {
                for pt in &line.pts {
                    let v = if axis { pt.x } else { pt.y };
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            hi - lo
        };
        assert!(
            (spread(&even, true) - spread(&odd, true)).abs() > 1e-6
                || (spread(&even, false) - spread(&odd, false)).abs() > 1e-6,
            "both honeycomb layers are the same slice"
        );
    }

    /// A layer bridges each cell once, and only once.
    ///
    /// The layer under test is a top skin: it is solid everywhere, it rests on sparse
    /// fill, and the layer below has a hole in it. So it carries both claims at once —
    /// an internal bridge over the sparse fill and a span over the hole — and the two
    /// masks must not overlap. Two passes used to emit a family each over the air cells
    /// (the air-mask pass and the classifier), and a total cannot tell that from one
    /// family with twice the plastic. This walks the beads and refuses a cell two of
    /// them both claim (docs/BUGS.md, B-8: 601.6 mm and 657.0 mm of bead on bridge30's
    /// z = 16.2, 1840.0 and 2264.7 on overhang_span's).
    #[test]
    fn internal_direction_can_follow_reset_or_override_the_shared_angle() {
        let mut params = BridgeParams::new(0.4);
        params.angle = Some(45.0);
        assert_eq!(params.internal_direction(), Some(45.0));
        params.internal_angle = Some(0);
        assert_eq!(params.internal_direction(), None);
        params.internal_angle = Some(180);
        assert_eq!(params.internal_direction(), Some(0.0));
        assert_eq!(params.angle, Some(45.0));
    }

    #[test]
    fn a_layer_bridges_each_cell_once() {
        let square = |x0: f64, y0: f64, x1: f64, y1: f64| {
            Region::new(vec![vec![
                V2::new(x0, y0),
                V2::new(x1, y0),
                V2::new(x1, y1),
                V2::new(x0, y1),
            ]])
        };
        let mut regions: Vec<Region> = (0..10).map(|_| square(0.0, 0.0, 40.0, 20.0)).collect();
        let hole = square(17.0, 7.0, 23.0, 13.0);
        let mut rings = square(0.0, 0.0, 40.0, 20.0).rings;
        for ring in hole.rings {
            let mut ring = ring;
            ring.reverse();
            rings.push(ring);
        }
        regions.push(Region::new(rings));
        regions.push(square(0.0, 0.0, 40.0, 20.0));
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.15;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        let k = 11;
        let lines = infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None);
        let grid = cache.grid();
        let mut owner: std::collections::HashMap<(i64, i64), usize> =
            std::collections::HashMap::new();
        let (mut spans, mut internals) = (0usize, 0usize);
        for (n, line) in lines.iter().enumerate() {
            match line.kind {
                Kind::Bridge => spans += 1,
                Kind::InternalBridge => internals += 1,
                _ => continue,
            }
            let (a, b) = (line.pts[0], line.pts[1]);
            // The middle half only: two beads of one family meet end to end, and a
            // bead laid along the part's boundary shares its outside cell with the
            // bead beside it. A duplicated family runs the whole span, so its beads
            // still collide in the middle.
            for step in 2..7 {
                let pt = a + (b - a) * (step as f64 / 8.0);
                let cell = (
                    ((pt.x - grid.grid.origin.x) / grid.grid.h).round() as i64,
                    ((pt.y - grid.grid.origin.y) / grid.grid.h).round() as i64,
                );
                if let Some(other) = owner.insert(cell, n) {
                    assert_eq!(
                        other, n,
                        "beads {other} and {n} both bridge the cell at {pt:?}"
                    );
                }
            }
        }
        assert!(spans > 0, "the deck's gap is a span and nothing bridged it");
        assert!(
            internals > 0,
            "the deck rests on sparse fill and nothing tagged it"
        );
    }

    #[test]
    fn a_solid_layer_resting_on_sparse_fill_is_an_internal_bridge() {
        let regions = stack(8);
        let cache = MaskCache::new(&regions, 0.4, 8);
        let p = WallParams::new(0.4, 3);
        let mut ip = InfillParams::new(0.4);
        ip.top_layers = 2;
        ip.bottom_layers = 1;
        ip.density = 0.15;
        let (mut bridged, mut plain) = (0usize, 0usize);
        for (k, region) in regions.iter().enumerate() {
            for line in infill_layer(region, &cache, k, 0.0, &p, &ip, None) {
                match line.kind {
                    Kind::Bridge | Kind::InternalBridge => bridged += 1,
                    Kind::Solid | Kind::TopSolid => plain += 1,
                    _ => {}
                }
            }
        }
        assert!(
            bridged > 0,
            "the layer under a top skin rests on sparse fill"
        );
        assert!(plain > 0, "the layer above that one rests on solid skin");
    }

    #[test]
    fn the_layer_above_a_bridge_is_not_a_bridge_again() {
        // A bridge prints solid and nozzle-tall, so the layer on top of it rests on
        // something, not on sparse fill. Measured on bridge30 and overhang_span: our engine
        // re-tagged the layers above a span and squashing them made the plate 2% heavier than
        // both references, which print solid infill there (docs/BUGS.md, B-5).
        let regions = spanned_plate(5, 6);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.5;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        let deck = infill_layer(&regions[5], &cache, 5, 0.0, &p, &ip, None);
        assert!(
            deck.iter().any(|l| l.kind == Kind::Bridge),
            "the plate's first layer spans the gap, so the test has a bridge to sit on"
        );
        let above = infill_layer(&regions[6], &cache, 6, 0.0, &p, &ip, None);
        // Over the gap only: above the legs the deck's own layer is sparse, so the first
        // layer on top of it really is an internal bridge there (that is B-8's case, not
        // this one).
        let gap_air = cache.air_below_bits(5);
        assert!(
            !above.iter().any(|l| {
                l.kind == Kind::InternalBridge && cache.grid().is_set(&gap_air, midpoint(l))
            }),
            "the layer above a bridge was tagged an internal bridge over the spanned gap"
        );
    }

    #[test]
    fn the_sparse_support_question_uses_the_shell_mask() {
        // `solid_bits_for` is what the filler prints solid, `vertical_shell` band included.
        // Asking the plain `solid_bits` left the torus's four shell bands tagged as internal
        // bridges (docs/BUGS.md, B-7): the band is solid on the layer below, so nothing on
        // top of it is bridging over sparse fill.
        let regions = cone(40);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.15;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        let thr = ip.skin_offset(&p);
        let (top, bottom) = ip.window();
        let mut checked = 0;
        for k in 1..regions.len() {
            let plain = cache.solid_bits(k - 1, top, bottom);
            let shell = cache.solid_bits_for(k - 1, &ip, thr);
            let band: Vec<u64> = shell.iter().zip(&plain).map(|(s, q)| s & !q).collect();
            if !band.iter().any(|w| *w != 0) {
                continue;
            }
            for (tag, band) in cache.sparse_below_bits(k, &ip, &p).iter().zip(&band) {
                assert_eq!(
                    tag & band,
                    0,
                    "layer {k} can tag a cell that layer {} prints solid as its shell band",
                    k - 1
                );
            }
            checked += 1;
        }
        assert!(
            checked > 0,
            "the cone never earned a shell band wider than the plain skin mask"
        );
    }

    #[test]
    fn a_layer_forced_solid_is_not_treated_as_sparse_support() {
        // `solid_every` prints a whole layer solid, and a solid layer supports what
        // is above it: the layer after it must not become a bridge over nothing.
        let regions = stack(8);
        let cache = MaskCache::new(&regions, 0.4, 8);
        let p = WallParams::new(0.4, 3);
        let mut ip = InfillParams::new(0.4);
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.density = 0.15;
        ip.solid_every = 3;
        // Layers 0, 3 and 6 are the solid ones, so it is 1, 4 and 7 that rest on
        // them and must not be bridges.
        for k in [1usize, 4, 7] {
            assert!(
                cache.sparse_below_bits(k, &ip, &p).iter().all(|w| *w == 0),
                "layer {k} sits on layer {} which is forced solid",
                k - 1
            );
        }
    }

    fn skin_lines(ip: &InfillParams, regions: &[Region], k: usize) -> Vec<Line> {
        let cache = MaskCache::new(regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        infill_layer(&regions[k], &cache, k, 0.0, &p, ip, None)
            .into_iter()
            // A skin line resting on sparse fill is an internal bridge, and it is
            // still skin: this helper asks which way the skin runs, not what class
            // it was given.
            .filter(|l| {
                matches!(
                    l.kind,
                    Kind::Solid | Kind::TopSolid | Kind::Bridge | Kind::InternalBridge
                )
            })
            .collect()
    }

    #[test]
    fn a_monotonic_skin_runs_one_way_on_every_layer() {
        let regions = stack(10);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        ip.top_pattern = SkinPattern::Monotonic;
        ip.bottom_pattern = SkinPattern::Monotonic;
        let direction = |lines: &[Line]| -> f64 {
            let line = lines.first().expect("a skin line exists");
            let d = line.pts[1] - line.pts[0];
            let angle = d.y.atan2(d.x).to_degrees();
            (angle + 180.0).rem_euclid(180.0)
        };
        // Bottom skin, because the first solid layer *above* sparse fill is given
        // over to a bridge and takes the bridge's angle instead (the test below).
        let first = direction(&skin_lines(&ip, &regions, 0));
        let second = direction(&skin_lines(&ip, &regions, 1));
        assert!(
            (first - second).abs() < 1.0,
            "monotonic turned from {first} to {second} on the next layer"
        );
    }

    #[test]
    fn the_first_solid_layer_over_sparse_fill_is_a_bridge_layer_whole() {
        let regions = stack(10);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        let lines = skin_lines(&ip, &regions, 8);
        assert!(
            !lines.is_empty() && lines.iter().all(|l| l.kind == Kind::InternalBridge),
            "the layer that rests on sparse fill is one bridge layer, not skin with a \
             bridge in it: {} lines, {} of them a bridge",
            lines.len(),
            lines
                .iter()
                .filter(|l| l.kind == Kind::InternalBridge)
                .count()
        );
        // One family: every line parallel to the first. The angle itself is chosen by
        // how much of the sparse fill below it lands on — 0, 45, 90 or 135 — so
        // naming one of them here would be over-fitting; that it is one direction is
        // the property the class has.
        let d = lines[0].pts[1] - lines[0].pts[0];
        let bridge = (d.y.atan2(d.x).to_degrees() + 180.0).rem_euclid(180.0);
        for line in &lines {
            let d = line.pts[1] - line.pts[0];
            let angle = (d.y.atan2(d.x).to_degrees() + 180.0).rem_euclid(180.0);
            assert!(
                (angle - bridge).abs() < 1.0,
                "the bridge is one family: expected {bridge}, got {angle}"
            );
        }
        let above = skin_lines(&ip, &regions, 9);
        assert!(
            above
                .iter()
                .all(|l| matches!(l.kind, Kind::Solid | Kind::TopSolid)),
            "the layer above it rests on solid and is skin again"
        );
    }

    #[test]
    fn a_rectilinear_skin_turns_ninety_degrees_between_layers() {
        let regions = stack(10);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        ip.top_pattern = SkinPattern::Rectilinear;
        ip.bottom_pattern = SkinPattern::Rectilinear;
        let direction = |lines: &[Line]| -> f64 {
            let line = lines.first().expect("a skin line exists");
            let d = line.pts[1] - line.pts[0];
            (d.y.atan2(d.x).to_degrees() + 180.0).rem_euclid(180.0)
        };
        let first = direction(&skin_lines(&ip, &regions, 8));
        let second = direction(&skin_lines(&ip, &regions, 9));
        assert!(
            (first - second).abs() > 45.0,
            "rectilinear kept {first} and {second}"
        );
    }

    #[test]
    fn a_concentric_skin_draws_closed_loops_and_no_straight_lines() {
        let regions = stack(10);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 2;
        ip.bottom_layers = 2;
        ip.top_pattern = SkinPattern::Concentric;
        ip.bottom_pattern = SkinPattern::Concentric;
        let lines = skin_lines(&ip, &regions, 9);
        assert!(!lines.is_empty(), "concentric printed nothing");
        assert!(
            lines.iter().all(|l| l.closed && l.pts.len() > 4),
            "a concentric skin is loops, so no line may be a two-point run"
        );
        let mut boxes: Vec<(f64, f64)> = lines
            .iter()
            .map(|l| {
                let mut b = hfw_kernel::Bounds::empty();
                for p in &l.pts {
                    b.add(*p);
                }
                (b.max.x - b.min.x, b.max.y - b.min.y)
            })
            .collect();
        boxes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        assert!(
            (boxes[0].0 - 20.0).abs() < 1.2,
            "the first loop hugs the edge, got {:.3} mm",
            boxes[0].0
        );
        assert!(
            (boxes[0].0 - boxes[1].0 - 0.8).abs() < 0.25,
            "loops are {:.3} and {:.3} mm wide, which is not one bead apart",
            boxes[0].0,
            boxes[1].0
        );
    }

    #[test]
    fn a_top_width_that_differs_from_the_solid_width_changes_the_bead() {
        let regions = stack(10);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 3;
        ip.bottom_layers = 1;
        let thin = skin_lines(&ip, &regions, 9);
        ip.top_width = 0.3;
        let fine = skin_lines(&ip, &regions, 9);
        let count = |lines: &[Line], w: f64| {
            lines
                .iter()
                .filter(|l| (l.width[0] - w).abs() < 1e-9)
                .count()
        };
        assert!(count(&thin, 0.4) > 0);
        assert!(
            count(&fine, 0.3) > count(&fine, 0.4),
            "the top surface did not move to its own width"
        );
    }

    #[test]
    fn a_solid_layer_every_n_thickens_the_interior_of_a_tall_part() {
        let regions = stack(12);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        let plain = skin_lines(&ip, &regions, 6).len();
        ip.solid_every = 3;
        let forced = skin_lines(&ip, &regions, 6).len();
        assert_eq!(
            plain, 0,
            "a mid part layer is not solid without the setting"
        );
        assert!(forced > 0, "the forced layer is solid");
        let neighbour = skin_lines(&ip, &regions, 7).len();
        assert_eq!(neighbour, 0, "the layers between stay sparse");
    }

    #[test]
    fn a_layer_below_the_area_threshold_is_filled_solid() {
        let tiny = vec![square(0.0, 0.0, 6.0, 6.0); 6];
        let big = vec![square(0.0, 0.0, 20.0, 20.0); 6];
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.solid_below_area = 70.0;
        assert!(
            !skin_lines(&ip, &tiny, 3).is_empty(),
            "36 mm2 is under the 70 mm2 threshold"
        );
        assert!(skin_lines(&ip, &big, 3).is_empty(), "400 mm2 is over it");
        ip.solid_below_area = 500.0;
        assert!(
            !skin_lines(&ip, &big, 3).is_empty(),
            "a higher threshold takes the big layer too"
        );
    }

    #[test]
    fn the_area_threshold_applies_to_each_island_not_to_the_layer() {
        let two = |small: f64| -> Region {
            Region::new(vec![
                vec![
                    V2::new(0.0, 0.0),
                    V2::new(20.0, 0.0),
                    V2::new(20.0, 20.0),
                    V2::new(0.0, 20.0),
                ],
                vec![
                    V2::new(30.0, 0.0),
                    V2::new(30.0 + small, 0.0),
                    V2::new(30.0 + small, small),
                    V2::new(30.0, small),
                ],
            ])
        };
        let regions = vec![two(6.0); 6];
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.solid_below_area = 70.0;
        let solid = skin_lines(&ip, &regions, 3);
        assert!(!solid.is_empty(), "the 36 mm2 island prints solid");
        assert!(
            solid.iter().all(|line| line.pts.iter().all(|p| p.x > 20.0)),
            "the 400 mm2 island stays sparse"
        );
        let everything = infill_layer(
            &regions[3],
            &MaskCache::new(&regions, 0.1, 12),
            3,
            0.0,
            &WallParams::new(0.4, 2),
            &ip,
            None,
        );
        assert!(
            everything
                .iter()
                .any(|line| line.pts.iter().any(|p| p.x < 20.0)),
            "the big island still gets sparse fill"
        );
    }

    #[test]
    fn the_area_threshold_is_measured_inside_the_wall_band() {
        let body = vec![
            V2::new(0.0, 0.0),
            V2::new(30.0, 0.0),
            V2::new(30.0, 30.0),
            V2::new(0.0, 30.0),
        ];
        let arm = vec![
            V2::new(50.0, 13.4),
            V2::new(100.0, 13.4),
            V2::new(100.0, 16.6),
            V2::new(50.0, 16.6),
        ];
        let regions = vec![Region::new(vec![body, arm]); 6];
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.15;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.solid_below_area = 70.0;
        ip.anchor = 0.0;
        ip.anchor_max = 0.0;
        let solid = skin_lines(&ip, &regions, 3);
        let in_arm = |line: &Line| line.pts.iter().all(|p| p.x > 51.0);
        assert!(
            solid.iter().any(in_arm),
            "the arm's 50 by 3.2 mm outline is 160 mm^2, but the strip left between two wall \
             bands is 1.3 by 50 mm and has to print solid"
        );
        assert!(
            !solid.iter().all(in_arm),
            "the 900 mm^2 body is over the threshold and stays sparse"
        );
        let sparse = sparse_layer(&ip, &regions, 3);
        assert!(
            sparse
                .iter()
                .any(|line| line.pts.iter().any(|p| p.x < 29.0)),
            "the body still gets sparse fill"
        );
    }

    fn sparse_layer(ip: &InfillParams, regions: &[Region], k: usize) -> Vec<Line> {
        infill_layer(
            &regions[k],
            &MaskCache::new(regions, 0.1, 12),
            k,
            0.0,
            &WallParams::new(0.4, 3),
            ip,
            None,
        )
        .into_iter()
        .filter(|line| line.kind == Kind::Infill)
        .collect()
    }

    #[test]
    fn the_anchor_joins_two_infill_lines_with_one_perimeter_segment() {
        let regions = stack(12);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.15;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.anchor = 0.0;
        ip.anchor_max = 0.0;
        let loose = sparse_layer(&ip, &regions, 6);
        assert!(loose.len() > 2, "the sparse fill is several separate lines");
        assert!(
            loose.iter().all(|line| line.pts.len() == 2),
            "with no anchor every line stands alone"
        );

        ip.anchor = 2.4;
        ip.anchor_max = 50.0;
        let joined = sparse_layer(&ip, &regions, 6);
        assert_eq!(joined.len(), 1, "one angle gives one continuous run");
        assert!(joined[0].pts.len() > 4, "the run walks the boundary");
        let length = joined[0].length();
        let loose_length: f64 = loose.iter().map(|line| line.length()).sum();
        assert!(
            length > loose_length,
            "the join adds the boundary segments it walks: {length} against {loose_length}"
        );
        let inner = ip.inner_offset(&WallParams::new(0.4, 3));
        let band = inner - 2.0 * ip.width - 1e-6;
        let (low, high) = (band, 20.0 - band);
        assert!(
            joined[0]
                .pts
                .iter()
                .all(|p| p.x >= low && p.x <= high && p.y >= low && p.y <= high),
            "the run has to stay inside the wall band, not on the part outline"
        );
    }

    #[test]
    fn dbg_join() {
        let regions = stack(12);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.15;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        ip.anchor = 2.4;
        ip.anchor_max = 50.0;
        let joined = sparse_layer(&ip, &regions, 6);
        for line in &joined {
            println!(
                "pts={} len={:.2} closed={}",
                line.pts.len(),
                line.length(),
                line.closed
            );
            for p in &line.pts {
                println!("   {:.3} {:.3}", p.x, p.y);
            }
        }
    }

    fn combine_cells(cache: &MaskCache, k: usize, top: usize, bottom: usize) -> Vec<u64> {
        cache.sparse_own_bits(k, top, bottom)
    }

    #[test]
    fn a_combined_layer_lays_the_plastic_of_the_layers_it_replaces() {
        let regions = stack(12);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        let plain = {
            let cache = MaskCache::new(&regions, 0.1, 12);
            (0..6)
                .map(|k| {
                    infill_layer(&regions[k], &cache, k, 0.0, &p, &ip, None)
                        .iter()
                        .map(|l| l.length() * l.width[0] * l.flow)
                        .sum::<f64>()
                })
                .collect::<Vec<f64>>()
        };
        let cache = MaskCache::new(&regions, 0.1, 12);
        let shared = combine_cells(&cache, 4, 1, 1);
        assert!(
            shared.iter().any(|w| *w != 0),
            "a solid cube has free cells to combine"
        );
        let combine = Combine {
            strip: &shared,
            extra: &shared,
            layers: 3,
        };
        let lines = infill_layer(&regions[4], &cache, 4, 0.0, &p, &ip, Some(&combine));
        let volume: f64 = lines.iter().map(|l| l.length() * l.width[0] * l.flow).sum();
        let plain_volume: f64 = plain[4] * 3.0;
        assert!(
            volume > plain_volume * 0.9 && volume < plain_volume * 1.1,
            "three layers of fill weigh {plain_volume:.2}, the combined one {volume:.2}"
        );
        let scaled = lines.iter().filter(|l| (l.flow - 3.0).abs() < 1e-9).count();
        assert!(scaled > 0, "no line carried the combined flow");
    }

    #[test]
    fn a_stripped_cell_is_left_empty_on_the_lower_layer() {
        let regions = stack(8);
        let p = WallParams::new(0.4, 2);
        let mut ip = InfillParams::new(0.4);
        ip.density = 0.2;
        ip.top_layers = 1;
        ip.bottom_layers = 1;
        let cache = MaskCache::new(&regions, 0.1, 8);
        let shared = combine_cells(&cache, 4, 1, 1);
        let strip = Combine {
            strip: &shared,
            extra: &[],
            layers: 3,
        };
        let lines = infill_layer(&regions[4], &cache, 4, 0.0, &p, &ip, Some(&strip));
        let inside = lines.iter().filter(|l| l.kind == Kind::Infill).count();
        assert_eq!(inside, 0, "the strip left sparse fill behind");
    }

    #[test]
    fn every_curve_skin_draws_and_stays_inside_its_mask() {
        for pattern in [
            SkinPattern::HilbertCurve,
            SkinPattern::ArchimedeanChords,
            SkinPattern::OctagramSpiral,
        ] {
            let regions = stack(10);
            let mut ip = InfillParams::new(0.4);
            ip.density = 0.2;
            ip.top_layers = 2;
            ip.bottom_layers = 1;
            ip.top_pattern = pattern;
            ip.bottom_pattern = pattern;
            let lines = skin_lines(&ip, &regions, 9);
            assert!(!lines.is_empty(), "{pattern:?} printed nothing");
            let length: f64 = lines.iter().map(|l| l.length()).sum();
            assert!(
                length > 40.0,
                "{pattern:?} covered only {length:.1} mm of a 20 mm face"
            );
        }
    }

    #[test]
    fn an_overhang_gets_a_loop_that_a_flat_layer_does_not() {
        let mut regions = stack(6);
        regions[4] = square(0.0, 0.0, 26.0, 20.0);
        let cache = MaskCache::new(&regions, 0.1, 12);
        let p = WallParams::new(0.4, 2);
        let ip = InfillParams::new(0.4);
        let overhang = crate::overhang_perimeter(&regions[4], &cache, 4, &p, &ip);
        assert!(!overhang.is_empty(), "the 6 mm lip produced no loop");
        assert!(
            overhang.iter().all(|l| l.kind == Kind::Side(0)),
            "the loop is not reported as the outer wall"
        );
        let flat = MaskCache::new(&regions, 0.1, 12);
        let none = crate::overhang_perimeter(&regions[3], &flat, 3, &p, &ip);
        assert!(
            none.is_empty(),
            "a layer over its own footprint needs no loop"
        );
    }
}
