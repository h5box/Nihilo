//! `nihilo check`: laws a design breaks on paper already. Everything here runs in
//! well under a millisecond per part and needs neither firmware nor layout.
//!
//! What only shows up in motion - inrush, ripple, firmware that enables the
//! wrong pull-up - is left to simulation.
#![deny(clippy::disallowed_methods)]

mod board;
mod bus;
mod commerce;
mod currents;
mod ends;
mod facts;
mod inlet;
mod labels;
mod leaks;
mod load;
mod machine;
mod mates;
mod measure;
mod power;
mod safety;
mod signal;
mod stop;
mod traffic;

pub use machine::{Feed, Hold, Numbers, check_machine, numbers};
use nihilo_ir::{Design, Diags};
pub use traffic::Busy;

/// Runs every rule. An empty result means: no reason found why this cannot work.
pub fn check(d: &Design) -> Diags {
    let f = facts::Facts::new(d);
    let mut out = Diags::default();
    power::check(&f, &mut out);
    inlet::check(&f, &mut out);
    mates::check(&f, &mut out);
    measure::check(&f, &mut out);
    signal::check(&f, &mut out);
    ends::check(&f, &mut out);
    leaks::check(&f, &mut out);
    load::check(&f, &mut out);
    currents::check(&f, &mut out);
    board::check(&f, &mut out);
    labels::check(&f, &mut out);
    commerce::check(&f, &mut out);
    safety::check(&f, &mut out);
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}
