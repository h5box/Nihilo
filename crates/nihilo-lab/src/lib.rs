//! Whatever needs many runs of the simulator: search, attacks, the production
//! test. Sessions run side by side on all processors, and nothing that is
//! reported depends on how many there are.

mod crew;
mod evolve;
pub mod kept;
pub mod plan;
mod redteam;

pub use crew::{Watch, play, side_by_side};
pub use evolve::{Evolution, EvolveOptions, evolve, explore, metric_unit};
pub use plan::{coverage, sheet, test_plan};
pub use redteam::{FIRST, Listed, RedteamOptions, attacks, redteam, redteam_kept};
