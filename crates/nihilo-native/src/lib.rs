//! The native back end: compiles a design and its firmware into an executable
//! that behaves like the finished device. See docs/ARCHITECTURE.md.
#![deny(clippy::disallowed_methods)]

pub mod aot;
pub mod board;
pub mod body;
pub mod build;
pub mod cc;
pub mod circuit;
pub mod elf;
pub mod firmware;
mod gather;
pub mod host;
mod joints;
pub mod judge;
pub mod machine;
pub mod mad;
pub mod means;
pub mod names;
pub mod native;
pub mod number;
pub mod ops;
pub mod page;
mod quiet;
pub mod run;
pub mod rv32;
pub mod session;
pub mod small;
pub mod thumb;
pub mod who;

pub use body::{Motion, Moves, Press, Track};
pub use build::{Image, build, build_with, text_of_models};
pub use circuit::final_word;
pub use firmware::{Firmware, board_header, build_firmware, firmware_files, headers, name_places};
pub use host::Host;
pub use joints::{judge as judge_motion, stance};
pub use judge::{Overload, broken_promises, findings, from_the_start, junction_watts, overloads};
pub use machine::{Played, Stand, Whole};
pub use mad::{Does, Mad, MadChip};
pub use means::{Window, windows};
pub use run::{At, Seconds, run_scenario, run_while};
pub use session::{Broken, Heard, Injection, RunOptions, Session, SessionOptions, Snapshot, Within};

/// Files of the interfaces in `rt/`; every object of an executable sees them.
pub const HEADERS: &[(&str, &str)] = &[
    ("nh_model.h", include_str!("../rt/nh_model.h")),
    ("nh_net.h", include_str!("../rt/nh_net.h")),
    ("nh_cpu.h", include_str!("../rt/nh_cpu.h")),
    ("nh_flash.h", include_str!("../rt/nh_flash.h")),
    ("nh_cortex.h", include_str!("../rt/nh_cortex.h")),
    ("nh_circuit.h", include_str!("../rt/nh_circuit.h")),
    // A model of a joint takes it in as it is.
    ("nh_watched.h", include_str!("../rt/nh_watched.h")),
    ("nh_watched.c", include_str!("../rt/nh_watched.c")),
];
