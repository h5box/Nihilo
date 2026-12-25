//! From factory files back to a source.
#![deny(clippy::disallowed_methods)]

mod board;
mod drills;
mod edges;
pub mod excellon;
mod firmware;
mod geometry;
pub mod gerber;
mod inner;
mod intake;
mod lands;
mod layers;
mod library;
mod locate;
mod modules;
mod names;
mod nets;
mod outline;
mod packages;
mod parts;
mod recover;
mod register;
mod search;
pub mod silk;
mod source;
mod tables;
mod text;
mod values;
mod wiring;

pub use board::Board;
pub use intake::{MAX_FILE, MAX_FILES, MAX_TOTAL};

use nihilo_ir::Diags;
use nihilo_lang::Registry;

#[derive(Clone, Debug, Default)]
pub struct Recovered {
    /// Files by path below the project directory.
    pub project: Vec<(String, Vec<u8>)>,
    /// What was assumed, and what is left to answer.
    pub notes: Diags,
}

/// `files` by name: Gerber, drill, BOM and placement files, alone or in archives.
pub fn decompile(files: &[(String, Vec<u8>)], registry: &Registry) -> Result<Recovered, Diags> {
    let (files, mut notes) = intake::take(files);
    match recover::project(&files, registry, &mut notes) {
        Ok(project) => Ok(Recovered { project, notes }),
        Err(mut errors) => {
            errors.extend(notes);
            Err(errors)
        }
    }
}
