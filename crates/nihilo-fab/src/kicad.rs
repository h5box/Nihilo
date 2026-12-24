//! The board as a KiCad 7 project, to look at, to check again, to go on with.
//!
//! Everything lies where the layout has it, to the nanometre. The lower left corner of
//! the board is the origin for drill and place files: plots with that origin have the
//! coordinates of the layout. Silkscreen is exported as it is printed, letters included,
//! as strokes; KiCad's own font looks different.

mod board;
mod project;
mod rules;
mod slit;

use crate::drc::{factory::possible, sound::sound};
use nihilo_ir::{Design, Layout};

/// `<name>.kicad_pcb` and, with our rules, `<name>.kicad_pro`; `<name>.kicad_dru` where the
/// voltage of a net asks for distances of its own. What makes no sense in the layout is left out; [`drc`](crate::drc) tells what that is.
pub fn kicad_project(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)> {
    let d = &possible(d);
    let (l, _) = sound(d, l);
    let name = crate::file_name(d);
    let project = format!("{name}.kicad_pro");
    let json = serde_json::to_string_pretty(&project::project(d, &project)).expect("strings and numbers can be written");
    let mut out = vec![(format!("{name}.kicad_pcb"), board::board(d, &l).into_bytes()), (project, json.into_bytes())];
    out.extend(rules::rules(d).map(|text| (format!("{name}.kicad_dru"), text.into_bytes())));
    out
}
