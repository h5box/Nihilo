//! From a design to a board: placement, routing, design rules, factory files,
//! cost. The rules and formats are in docs/FAB.md.
#![deny(clippy::disallowed_methods)]

mod assembly;
mod board;
mod bodies;
mod cost;
mod drc;
mod drill;
mod gerber;
mod kicad;
mod layout;
pub mod markdown;
mod order;
mod purchase;
mod several;
mod sheet;
mod zip;

pub use zip::archive;

pub use board::{Board, BoardText, Fit, board_text};
pub use bodies::{Bodies, OwnSolid};
pub use cost::{FEEDER_USD, OWNED, cost, feeders, needs_feeder};
pub use drc::drc;
pub use kicad::kicad_project;
pub use layout::{
    Heard, LayoutOptions, Most, Shown, add_spots, arranged, filled, layout, layout_for, layout_heard, lettered, named_already, pierced,
    reads, remarks, route, route_cool, said_of_ground, silent_ground, unlettered, unnamed, unpierced, warmest_kelvin, whole_nm,
};
pub use several::{BoardOrder, Bought, Job, MachineCost, SharedPart, machine_cost};
pub use sheet::{Beside, NOTES, order_sheet, order_sheet_with};

use nihilo_ir::{Design, Layout};

/// Board files, their archive, and the lists for assembly and purchase, by path
/// below `electronics/`.
pub fn factory_files(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)> {
    factory_files_with(d, l, &Beside::default())
}

/// The same with what is known only where the whole package is made.
pub fn factory_files_with(d: &Design, l: &Layout, beside: &Beside) -> Vec<(String, Vec<u8>)> {
    let name = file_name(d);
    let mut board: Vec<(String, Vec<u8>)> =
        gerber::gerber_files(d, l).into_iter().map(|(kind, file)| (format!("{name}.{kind}"), file.into_bytes())).collect();
    board.push((format!("{name}-PTH.drl"), drill::drill_file(d, l, true).into_bytes()));
    board.push((format!("{name}-NPTH.drl"), drill::drill_file(d, l, false).into_bytes()));
    let mut out = vec![(format!("{name}-gerber.zip"), zip::archive(&board))];
    out.extend(board.into_iter().map(|(file, data)| (format!("gerber/{file}"), data)));
    let placed = assembly::placed(d, l);
    out.push((format!("{name}-bom.csv"), assembly::bill(d, &placed).into_bytes()));
    out.push((format!("{name}-cpl.csv"), assembly::positions(&placed).into_bytes()));
    let order = order::Order::new(d, l, d.limits.quantity);
    out.push(("purchase.csv".into(), purchase::shopping_list(&order, beside.screw_mm, beside.door_mm).into_bytes()));
    out
}

/// The name of a device as the factory accepts it in the name of a file: letters,
/// digits, `-`, `_` and `.`. Runs of anything else become one `-`.
pub fn file_name(d: &Design) -> String {
    let mut out = String::new();
    for c in d.name.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => out.push(c),
            _ if out.ends_with('-') => {}
            _ => out.push('-'),
        }
    }
    match out.trim_matches(['-', '.']) {
        "" => "board".into(),
        name => name.into(),
    }
}
