//! G-code emission and an independent safety verifier.
//!
//! The writer turns planned bead paths into machine commands. Each segment's
//! extrusion is derived from the segment's own width, so a variable-width bead
//! is correct on firmware that knows nothing about variable widths: the `E`
//! value carries the volume. The `;WIDTH:` comments are annotation only.
//!
//! The verifier re-reads the finished file as text and applies printer physics
//! to it, rather than trusting the writer's bookkeeping. It is the only check
//! that can catch a bug in the writer, because it shares no state with it.
//!
//! The time estimate runs the same way the machine would: every emitted move goes
//! through a trapezoidal planner with the profile's acceleration and cornering
//! model, so a file full of short segments is not reported as if the nozzle
//! reached every commanded speed instantly.

#![forbid(unsafe_code)]

mod error;
mod move_plan;
mod route;
mod sparse_start;
mod time;
mod writer;

pub mod bgcode;
pub mod thumb;
pub mod verify;

pub use error::GcodeError;
pub use move_plan::{MoveKind, MovePlan, PlannedLayerMoves, PlannedMove};
pub use time::{Move, Planner, Tune};
pub use verify::{verify, VerifyReport};
pub use writer::{
    feature_of, generate, generate_with_extras, generate_with_markers, generate_with_paint,
    generate_with_raft_height, path_speed, skirt_paths, Extras, Feature, Gcode, GcodeStats,
    ModelExtent, Path,
};

pub use hfw_toolpath::{bead_area, bead_width};

/// The volumetric flow a path may not exceed, in mm³/s; zero means no limit.
///
/// Two numbers can set it: the machine's own ceiling and the filament's. The
/// lower wins, because a filament that cannot take the flow is a property of the
/// plastic and not of the printer.
fn volumetric_limit(cfg: &hfw_config::PrinterConfig) -> f64 {
    match (
        cfg.max_volumetric_speed > 0.0,
        cfg.filament_max_volumetric_speed > 0.0,
    ) {
        (true, true) => cfg
            .max_volumetric_speed
            .min(cfg.filament_max_volumetric_speed),
        (true, false) => cfg.max_volumetric_speed,
        (false, true) => cfg.filament_max_volumetric_speed,
        (false, false) => 0.0,
    }
}
