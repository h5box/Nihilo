//! `nihilo check`: laws a design breaks on paper already. Everything here runs in
//! well under a millisecond per part and needs neither firmware nor layout.
//!
//! What only shows up in motion - inrush, ripple, firmware that enables the
//! wrong pull-up - is left to simulation.
#![deny(clippy::disallowed_methods)]

mod board;
mod bus;
mod camera;
mod catch;
mod cell;
mod commerce;
mod currents;
mod ends;
mod facts;
mod gap;
mod gates;
mod inlet;
mod kicks;
mod labels;
mod leaks;
mod load;
mod loose;
mod machine;
mod magnet;
mod mates;
mod measure;
mod power;
mod safety;
mod series;
mod signal;
mod sparks;
mod stop;
mod traffic;

pub use machine::{Feed, Hold, Line, Numbers, check_machine, check_machine_with, numbers, weight};
use nihilo_ir::{Design, Diag, Diags, NetId, PartClass, Range};
pub use stop::proof;
pub use traffic::Busy;

/// What a net is sure to lie between, by what its maker promises, and whether a part of the board
/// makes it; `None` if nobody promises anything.
pub fn promised(d: &Design, net: NetId) -> Option<(Range, bool)> {
    let f = facts::Facts::new(d);
    power::kept_at(&f, net).map(|(from, range)| (range, d.def(from.part).class == PartClass::Regulator))
}

/// Runs every rule. An empty result means: no reason found why this cannot work.
/// Supplies that vary are looked at with all of them at their lower end, and with all of them at their upper one.
pub fn check(d: &Design) -> Diags {
    let varies: Vec<&str> = d.nets.iter().filter(|n| n.class.varies_to_volts.is_some()).map(|n| n.name.as_str()).collect();
    let mut low = at_one_end(d);
    // Asked of both ends at once.
    let mut sources = Diags::default();
    power::sources(&facts::Facts::new(d), &mut sources);
    if varies.is_empty() {
        low.extend(sources);
        low.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
        return low;
    }
    let mut upper = d.clone();
    for net in &mut upper.nets {
        net.volts = net.class.varies_to_volts.or(net.volts);
    }
    let high = at_one_end(&upper);
    let same = |a: &Diag, b: &Diag| (&a.code, &a.span, &a.subject) == (&b.code, &b.span, &b.subject);
    let mut out = Diags::default();
    let ends = [("lower", &low, &high), ("upper", &high, &low)];
    for (end, here, there) in ends {
        for found in &here.0 {
            // What both ends have is told once, at the worse of the two.
            let worse = |x: &Diag| x.severity > found.severity || (x.severity == found.severity && end == "lower");
            match there.0.iter().find(|x| same(x, found)) {
                Some(other) if worse(other) => {}
                Some(_) => out.push(found.clone()),
                None => {
                    let mut told = found.clone();
                    told.message = format!("{} (with {} at the {end} end)", told.message, varies.join(", "));
                    out.push(told);
                }
            }
        }
    }
    out.extend(sources);
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}

fn at_one_end(d: &Design) -> Diags {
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
    catch::check(&f, &mut out);
    sparks::check(&f, &mut out);
    kicks::check(&f, &mut out);
    magnet::check(&f, &mut out);
    camera::check(&f, &mut out);
    loose::check(&f, &mut out);
    series::check(&f, &mut out);
    gap::check(&f, &mut out);
    gates::check(&f, &mut out);
    cell::check(&f, &mut out);
    board::check(&f, &mut out);
    labels::check(&f, &mut out);
    commerce::check(&f, &mut out);
    safety::check(&f, &mut out);
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}
