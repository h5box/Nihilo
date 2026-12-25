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
mod facts;
mod inlet;
mod labels;
mod load;
mod machine;
mod mates;
mod measure;
mod power;
mod safety;
mod signal;
mod stop;
mod traffic;

pub use machine::{Feed, Hold, Numbers, check_machine, check_machine_with, numbers};
use nihilo_ir::{Design, Diags};
pub use stop::proof;
pub use traffic::Busy;

/// Runs every rule. An empty result means: no reason found why this cannot work.
/// The same with every supply at the lower end of its range. None if no supply has a range.
fn at_lowest(d: &Design) -> Option<Design> {
    d.nets.iter().any(|n| n.class.least_volts.is_some()).then(|| {
        let mut low = d.clone();
        low.nets.iter_mut().for_each(|n| n.volts = n.class.least_volts.take().or(n.volts));
        low
    })
}

/// Adds what is wrong at the other end of a range. The same finding stays once, as it is worse.
fn join(out: &mut Diags, more: Diags) {
    for d in more.0 {
        match out.0.iter_mut().find(|x| (&x.code, &x.subject, &x.span) == (&d.code, &d.subject, &d.span)) {
            Some(x) if d.severity > x.severity => *x = d,
            Some(_) => {}
            None => out.push(d),
        }
    }
}

pub fn check(d: &Design) -> Diags {
    let f = facts::Facts::new(d);
    let electrical = |f: &facts::Facts| {
        let mut out = Diags::default();
        power::check(f, &mut out);
        inlet::check(f, &mut out);
        mates::check(f, &mut out);
        measure::check(f, &mut out);
        signal::check(f, &mut out);
        load::check(f, &mut out);
        currents::check(f, &mut out);
        out
    };
    let mut out = electrical(&f);
    if let Some(low) = at_lowest(d) {
        join(&mut out, electrical(&facts::Facts::new(&low)));
    }
    power::sources(&f, &mut out);
    board::check(&f, &mut out);
    labels::check(&f, &mut out);
    commerce::check(&f, &mut out);
    safety::check(&f, &mut out);
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}
