//! The rule check, on boards that are right and on boards that are not.

#[path = "drc/board.rs"]
mod board;

use board::{finished, sentinel};
use nihilo_fab::drc;

#[test]
fn a_good_board_gives_no_finding() {
    let d = sentinel();
    let l = finished(&d, 1);
    let t = std::time::Instant::now();
    let found = drc(&d, &l);
    eprintln!("{:?}", t.elapsed());
    assert!(found.0.is_empty(), "{}", found.render(&Default::default()));
}
