//! Signals that are to run side by side, measured on the copper that is there.

use super::fault::short;
use nihilo_geom::classes::{PairForm, pair_form};
use nihilo_geom::{Point, point_segment};
use nihilo_ir::*;
use serde_json::json;

/// Between two places at which a track is looked at.
const STEP_MM: f64 = 0.1;
/// Width and gap may be off by this much: a hundredth is what [`pair_form`] rounds to.
const SAME_MM: f64 = 0.011;
/// Ohms may be off by this part; the factory itself promises no more.
const SAME_OHMS: f64 = 0.1;
/// A pair has to spread at both ends to reach its pads.
const SPREAD_MM: f64 = 5.0;

pub fn check(d: &Design, l: &Layout, out: &mut Diags) {
    for p in &d.pairs {
        let names = p.nets.map(|n| d.nets[n].name.clone());
        let form = pair_form(&d.board, p.ohms);
        let size = format!("{} mm wide and {} mm apart", short(form.width_mm), short(form.gap_mm));
        let found = |what: String, help: String| {
            let [a, b] = &names;
            Diag::warning("F023", what).about(a.clone()).about(b.clone()).at_opt(p.origin.as_ref()).help(help)
        };
        if (form.ohms / p.ohms - 1.0).abs() > SAME_OHMS {
            let what = format!("{} and {} cannot get {} ohm: {size} they have {:.0}", names[0], names[1], short(p.ohms), form.ohms);
            let help = "let `track` and `clearance` in `rules` be smaller, or take another `stackup`".into();
            out.push(found(what, help).data(json!({ "ohms": p.ohms, "reached_ohms": form.ohms })));
            continue;
        }
        let [(own, long), (_, other)] = [beside(l, p.nets, &form), beside(l, [p.nets[1], p.nets[0]], &form)];
        let long = long.max(other);
        if long - own > SPREAD_MM {
            let what = format!("{} and {} run as a pair of {} ohm for {own:.0} of {long:.0} mm", names[0], names[1], short(p.ohms));
            let help = format!("lay them {size}; with slow edges it does not matter, with fast ones they reflect");
            let numbers = json!({ "paired_mm": own, "length_mm": long, "width_mm": form.width_mm, "gap_mm": form.gap_mm });
            out.push(found(what, help).data(numbers));
        }
    }
}

/// Millimetres of the first net that have the form of the pair, and all of them.
fn beside(l: &Layout, [net, other]: [NetId; 2], form: &PairForm) -> (f64, f64) {
    let of = |n: NetId| l.tracks.iter().filter(move |t| t.net == n);
    let wide = |t: &Track| (t.width_mm - form.width_mm).abs() < SAME_MM;
    let (mut paired, mut all) = (0.0, 0.0);
    for t in of(net) {
        let length = (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
        let steps = (length / STEP_MM).ceil().max(1.0);
        all += length;
        if !wide(t) {
            continue;
        }
        let good = |p: Point| {
            let near = of(other).filter(|o| o.layer == t.layer && wide(o));
            let apart = near.map(|o| point_segment(p, o.from, o.to)).fold(f64::MAX, f64::min);
            (apart - form.width_mm - form.gap_mm).abs() < SAME_MM
        };
        let at = |k: f64| {
            let part = (k + 0.5) / steps;
            (t.from.0 + part * (t.to.0 - t.from.0), t.from.1 + part * (t.to.1 - t.from.1))
        };
        paired += (0..steps as u32).filter(|k| good(at(f64::from(*k)))).count() as f64 * length / steps;
    }
    (paired, all)
}
