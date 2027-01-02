//! Whatever needs many runs of the simulator: search, attacks, the production
//! test. Sessions run side by side on all processors, and nothing that is
//! reported depends on how many there are.
#![deny(clippy::disallowed_methods)]

mod assault;
mod crew;
mod evolve;
pub mod faults;
pub mod kept;
mod mad;
pub mod plan;
mod redteam;
mod replay;
pub mod times;

pub use assault::{assault, attacks_on, overdriven};
pub use crew::{News, Watch, missed, play, side_by_side, steps_every, word};
pub use evolve::{Evolution, EvolveOptions, evolve, explore, metric_unit};
pub use plan::{Work, contacts, coverage, coverage_kept, sheet, starts, test_plan, test_plan_kept, text_of_jig};
pub use redteam::said::kind;
pub use redteam::{FIRST, Listed, RedteamOptions, attacks, redteam, redteam_kept, shelf};
pub use replay::{Apart, Channel, Explanation, Kind, Parting, Record, ReplayOptions, ReplayReport, replay};
