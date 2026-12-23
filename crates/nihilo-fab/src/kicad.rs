//! The board as a KiCad 7 project, to look at, to check again, to go on with.
//!
//! Everything lies where the layout has it, to the nanometre. The lower left corner of
//! the board is the origin for drill and place files: plots with that origin have the
//! coordinates of the layout. Silkscreen is exported as it is printed, letters included,
//! as strokes; KiCad's own font looks different.

mod board;
mod project;
mod slit;

pub(crate) use project::mask_web_mm;

use crate::drc::{possible, sound::sound};
use nihilo_ir::{Design, Layout};

/// `<name>.kicad_pcb` and, with our rules, `<name>.kicad_pro`. What makes no sense in the
/// layout is left out; [`drc`](crate::drc) tells what that is.
pub fn kicad_project(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)> {
    let d = &possible(d);
    let (l, _) = sound(d, l);
    let name = file_name(&d.name);
    let project = format!("{name}.kicad_pro");
    let json = serde_json::to_string_pretty(&project::project(d, &project)).expect("strings and numbers can be written");
    vec![(format!("{name}.kicad_pcb"), board::board(d, &l).into_bytes()), (project, json.into_bytes())]
}

/// Letters, digits, `-`, `_` and `.`; everything else becomes `_`.
fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' };
    let out: String = name.chars().map(safe).collect();
    if out.trim_matches(['.', '_']).is_empty() { "board".into() } else { out }
}
