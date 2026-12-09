//! The moves a job is printed with, as data rather than as text.
//!
//! The writer already decides every one of them: what travels, what retracts, where the
//! seam sits and at what speed, fan and temperature each bead is laid. A preview that
//! rebuilt any of that from the plan would be a second opinion about the same file, so
//! this records the moves at the point they are written instead. [`crate::Gcode::moves`]
//! is the result, and it cannot disagree with the G-code beside it because both come from
//! the same pass (docs/PREVIEW-RENDERER.md, HR-4 and HR-5 in the application's
//! `docs/HFW-REQUESTS.md`).

use crate::writer::Feature;

/// What a move does. Everything except [`MoveKind::Extrude`] deposits no plastic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveKind {
    /// A bead, in the path's own feature.
    Extrude,
    /// A non-extruding move between two points.
    Travel,
    /// The nozzle dragged back along the bead it just laid, without extruding.
    Wipe,
    /// Filament pulled back, or a `G10` on a machine with firmware retraction.
    Retract,
    /// Filament pushed back before the next bead, or a `G11`.
    Unretract,
    /// The point where a closed perimeter loop starts, which is where its seam is.
    Seam,
}

impl MoveKind {
    /// The name a preview or a legend uses for this kind.
    pub fn label(self) -> &'static str {
        match self {
            MoveKind::Extrude => "extrude",
            MoveKind::Travel => "travel",
            MoveKind::Wipe => "wipe",
            MoveKind::Retract => "retract",
            MoveKind::Unretract => "unretract",
            MoveKind::Seam => "seam",
        }
    }
}

/// One machine move, in the file's own coordinates.
///
/// A move that does not change position — a retract, an unretract, a seam — has equal
/// start and end. Speeds are millimetres per second, `flow` is the volumetric rate the
/// bead is laid at in cubic millimetres per second, `fan` is the duty the machine is
/// running at 0-100, and `temperature` is the nozzle's target in degrees Celsius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedMove {
    /// Where the move starts, in millimetres.
    pub start: [f64; 3],
    /// Where it ends, in millimetres.
    pub end: [f64; 3],
    /// What the move does.
    pub kind: MoveKind,
    /// The feature an extruding move belongs to; `None` for the other kinds.
    pub feature: Option<Feature>,
    /// Bead width at the start of the move, in millimetres.
    pub width_start: f64,
    /// Bead width at the end of the move, in millimetres.
    pub width_end: f64,
    /// Speed the move is printed or travelled at, in millimetres per second.
    pub speed: f64,
    /// Volumetric flow of an extruding move, in cubic millimetres per second.
    pub flow: f64,
    /// Fan duty while the move runs, 0-100.
    pub fan: f64,
    /// Nozzle target while the move runs, in degrees Celsius.
    pub temperature: f64,
    /// Layer index the move belongs to, 0-based.
    pub layer: u32,
    /// Tool index. This engine is single-extruder, so it is always 0.
    pub tool: u8,
    /// Filament index. This engine is single-extruder, so it is always 0.
    pub filament: u8,
}

/// One layer's slice of the move list, and what it is estimated to cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedLayerMoves {
    /// Layer index, 0-based.
    pub index: usize,
    /// Height of the layer's top surface.
    pub print_z: f64,
    /// Height of the layer's bottom surface.
    pub bottom_z: f64,
    /// Index of the layer's first move in [`MovePlan::moves`].
    pub first_move: u32,
    /// Number of moves in the layer.
    pub move_count: u32,
    /// Estimated time of the layer, in seconds.
    pub seconds: f64,
}

/// Every move a job prints, and the per-layer table over it.
///
/// The first layer owns any moves written before the layer loop — the skirt and a raft —
/// so `layers[0].first_move` is 0 and its `move_count` includes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MovePlan {
    /// The moves, in the order the file prints them.
    pub moves: Vec<PlannedMove>,
    /// One entry per layer in the job.
    pub layers: Vec<PlannedLayerMoves>,
}

impl MovePlan {
    /// Number of moves of one kind.
    ///
    /// This is what the legend's toggle needs: a count per kind, beside the geometry the
    /// preview draws.
    pub fn count(&self, kind: MoveKind) -> usize {
        self.moves.iter().filter(|m| m.kind == kind).count()
    }

    /// Estimated time of the whole plan in seconds, as the per-layer entries report it.
    pub fn seconds(&self) -> f64 {
        self.layers.iter().map(|l| l.seconds).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_small_enough_to_hold_a_whole_job() {
        let size = std::mem::size_of::<PlannedMove>();
        // The 500k-move worst case in docs/PREVIEW-RENDERER.md is what this budget is for.
        assert!(
            size <= 128,
            "a planned move grew to {size} bytes; 500k of them would cost {} MB",
            500_000 * size / (1024 * 1024)
        );
    }
}
