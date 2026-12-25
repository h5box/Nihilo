//! Signals that are to run side by side, measured on the copper that is there: whether they
//! have the form that their impedance asks for, are equally long, change the layer together and
//! always have a plane next to them.

pub(super) mod way;
use nihilo_ir::math::Exact as _;

use super::fault::{short, side};
use super::scene::{Form, Scene, What};
use nihilo_geom::classes::{PairForm, pair_form};
use nihilo_geom::{Point, Rect, contains, point_segment};
use nihilo_ir::*;
use serde_json::json;
use way::{Way, Ways};

/// Between two places at which a track is looked at.
const STEP_MM: f64 = 0.1;
/// Width and gap may be off by this much: a hundredth is what [`pair_form`] rounds to.
const SAME_MM: f64 = 0.011;
/// Ohms may be off by this part; the factory itself promises no more.
const SAME_OHMS: f64 = 0.1;
/// For each pad a pair may run this far in another form, to reach it. A protector in SOT-23-6
/// needs 3.8 mm for each of its pads, with the way between them, a USB-C socket 2.5 mm and a chip
/// with a pitch of 0.5 mm 1.3 mm.
const SPREAD_MM: f64 = 3.0;
/// Between two places where the pair has its form it may leave it for so long, for vias or a
/// detour: 20 ps there and as many back, short against edges of 500 ps as USB 2.0 has them.
const SHORT_MM: f64 = 3.0;
/// Between the two vias of a pair.
const TOGETHER_MM: f64 = 2.0;
/// From a via of a pair to one of ground: 200 mil, Texas Instruments, SPRAAR7J, 2.5.
const RETURN_MM: f64 = 5.08;
/// Holes of the pair itself part the plane around them.
const OWN_HOLE_MM: f64 = 1.0;

/// USB of 12 Mbit/s: its edges last 4 ns at least (USB 2.0, table 7-9), in which they run 600 mm on a board. A wire
/// of a sixth of that behaves like one voltage, whatever its impedance is.
const SLOW_MM: f64 = 100.0;

/// Pads of each of the two nets, each pad a layer and a number in the copper of that layer.
type Ends = [Vec<(usize, usize)>; 2];
/// Where the pair ends or what it passes, by name.
type Station = (String, Ends);

pub fn check(s: &Scene, out: &mut Diags) {
    for p in &s.d.pairs {
        let [a, b] = p.nets.map(|n| s.d.nets[n].name.clone());
        let slow = is_slow(s, p);
        let found = |code: &str, what: String, help: String| {
            let (d, help) = match slow {
                true => (Diag::warning(code, what), format!("at 12 Mbit/s so short a wire works without it, faster ones need it: {help}")),
                false => (Diag::error(code, what), help),
            };
            d.about(a.clone()).about(b.clone()).at_opt(p.origin.as_ref()).help(help)
        };
        form(s, p, [&a, &b], &found, out);
        lengths(s, p, [&a, &b], &found, out);
        planes(s, p, [&a, &b], &found, out);
    }
}

/// Whether both lead to a controller that speaks USB with 12 Mbit/s, straight or through a resistor, and
/// neither is long.
fn is_slow(s: &Scene, p: &NetPair) -> bool {
    let d = s.d;
    let speaks = |r: &PinRef| {
        let mut functions = d.functions.iter().filter(|f| f.part == r.part && f.interface == Interface::Usbfs);
        functions.any(|f| f.pins.iter().any(|(_, pin)| *pin == r.pin))
    };
    let behind = |net: NetId| {
        d.nets[net].pins.iter().filter_map(move |r| {
            let part = &d.parts[r.part];
            let e = part.elements.iter().find(|e| e.kind == ElementKind::Resistor && e.nodes.contains(&Node::Pin(r.pin)))?;
            e.nodes.iter().find_map(|n| if let Node::Pin(i) = n { part.pins[*i].filter(|x| *x != net) } else { None })
        })
    };
    let long = |net: NetId| s.l.tracks.iter().filter(|t| t.net == net).map(|t| (t.to.0 - t.from.0).hypot_(t.to.1 - t.from.1)).sum::<f64>();
    let leads = |net: NetId| std::iter::once(net).chain(behind(net)).any(|n| d.nets[n].pins.iter().any(speaks));
    p.nets.into_iter().all(|n| leads(n) && long(n) <= SLOW_MM)
}

type Found<'a> = &'a dyn Fn(&str, String, String) -> Diag;

/// Width and gap, wherever the two run.
fn form(s: &Scene, p: &NetPair, [a, b]: [&str; 2], found: Found, out: &mut Diags) {
    let (d, l) = (s.d, s.l);
    let mut layers: Vec<Copper> = l.tracks.iter().filter(|t| p.nets.contains(&t.net)).map(|t| t.layer).collect();
    layers.push(Copper::TOP);
    layers.sort_unstable();
    layers.dedup();
    let forms: Vec<(Copper, PairForm)> = layers.into_iter().map(|c| (c, pair_form(&d.board, c, p.ohms))).collect();
    let size = |f: &PairForm| format!("{} mm wide and {} mm apart", short(f.width_mm), short(f.gap_mm));
    // The side with the parts always counts: there the pads are.
    let first = &forms[0].1;
    if (first.ohms / p.ohms - 1.0).abs() > SAME_OHMS {
        let what = format!("{a} and {b} cannot get {} ohm: {} they have {:.0}", short(p.ohms), size(first), first.ohms);
        let help = "let `track` and `clearance` in `rules` be smaller, or take another `stackup`".into();
        out.push(found("F023", what, help).data(json!({ "ohms": p.ohms, "reached_ohms": first.ohms })));
        return;
    }
    let [(own, long), (_, other)] = [beside(l, p.nets, &forms), beside(l, [p.nets[1], p.nets[0]], &forms)];
    let long = long.max(other);
    let pads = |net: NetId| s.copper.iter().flatten().filter(|c| c.net == Some(net) && matches!(c.what, What::Pad(..))).count();
    let spread = SPREAD_MM * p.nets.map(pads).into_iter().max().unwrap_or(0).max(2) as f64;
    if long - own > spread {
        let what = format!("{a} and {b} run as a pair of {} ohm for {own:.0} of {long:.0} mm", short(p.ohms));
        let help = format!(
            "let their pads face each other with room between, or lay them {}; without `pair` they are two signals like others, which slow edges allow",
            size(first)
        );
        let numbers = json!({ "paired_mm": own, "length_mm": long, "width_mm": first.width_mm, "gap_mm": first.gap_mm });
        out.push(found("F023", what, help).data(numbers));
    }
}

/// From station to station both are equally long and change the layer side by side, with a via of
/// ground next to them that takes the current of the plane along.
fn lengths(s: &Scene, p: &NetPair, [a, b]: [&str; 2], found: Found, out: &mut Diags) {
    let ways = p.nets.map(|n| Ways::new(s, n));
    let stations = stations(s, p.nets);
    let mut worst: Option<(f64, String)> = None;
    let mut apart: Option<Point> = None;
    let mut alone: Option<Point> = None;
    let at = |v: usize| (s.l.vias[v].x_mm, s.l.vias[v].y_mm);
    let far = |p: Point, q: Point| (p.0 - q.0).hypot_(p.1 - q.1);
    let grounds = grounds(s);
    for (i, (from, own)) in stations.iter().enumerate() {
        for (to, other) in &stations[i + 1..] {
            let [Some(x), Some(y)] = [0, 1].map(|k| ways[k].between(&own[k], &other[k])) else { continue };
            let more = (x.mm - y.mm).abs();
            if more > p.skew_mm && worst.as_ref().is_none_or(|(w, _)| more > *w) {
                worst = Some((more, format!("{a} is {:.2} mm long from {from} to {to} and {b} {:.2} mm", x.mm, y.mm)));
            }
            let lonely = |x: &Way, y: &Way| x.vias.iter().map(|v| at(*v)).find(|v| y.vias.iter().all(|o| far(*v, at(*o)) > TOGETHER_MM));
            apart = apart.or_else(|| lonely(&x, &y)).or_else(|| lonely(&y, &x));
            let without = |v: &Point| grounds.iter().all(|g| far(*v, *g) > RETURN_MM);
            alone = alone.or_else(|| x.vias.iter().chain(&y.vias).map(|v| at(*v)).find(without));
        }
    }
    if let Some((more, what)) = worst {
        let help =
            "make a detour in the shorter one, or let their pads face each other; `within` behind `pair` says how much they may differ";
        out.push(found("F025", what, help.into()).data(json!({ "differ_mm": more, "allowed_mm": p.skew_mm })));
    }
    if let Some((x, y)) = apart {
        let what = format!("one of {a} and {b} changes the layer alone, at {x:.1} mm {y:.1} mm");
        out.push(found("F026", what, format!("put the vias of both side by side, {TOGETHER_MM} mm apart at most")));
    } else if let Some((x, y)) = alone {
        let what = format!("{a} and {b} change the layer at {x:.1} mm {y:.1} mm without a way for the current below them");
        out.push(found("F026", what, format!("put a via of ground beside them, {RETURN_MM} mm away at most")));
    }
}

/// Middles of everything that joins ground through the board.
fn grounds(s: &Scene) -> Vec<Point> {
    let ground = |n: Option<NetId>| n.is_some_and(|n| s.d.nets[n].kind == NetKind::Ground);
    let vias = s.l.vias.iter().filter(|v| ground(Some(v.net))).map(|v| (v.x_mm, v.y_mm));
    let pads = s.l.placements.iter().flat_map(|p| p.pads(s.d.footprint(p.part)).map(move |(pad, at, _)| (p.part, pad, at)));
    let pads = pads.filter(|(part, pad, _)| pad.kind == PadKind::Tht && ground(s.d.pad_net(*part, pad))).map(|(.., at)| at);
    vias.chain(pads).collect()
}

/// Parts with pads of both nets, and of the others the two that are closest: resistors in
/// series are one part for each wire.
fn stations(s: &Scene, nets: [NetId; 2]) -> Vec<Station> {
    let mut parts: Vec<(PartId, Ends)> = Vec::new();
    for (layer, copper) in s.copper.iter().enumerate() {
        for (i, c) in copper.iter().enumerate() {
            let (What::Pad(part, _), Some(k)) = (c.what, nets.iter().position(|n| c.net == Some(*n))) else { continue };
            let known = parts.iter().position(|(p, _)| *p == part).unwrap_or_else(|| {
                parts.push((part, Default::default()));
                parts.len() - 1
            });
            parts[known].1[k].push((layer, i));
        }
    }
    parts.sort_by_key(|(part, _)| *part);
    let name = |part: PartId| s.d.parts[part].path.clone();
    let (both, single): (Vec<_>, Vec<_>) = parts.into_iter().partition(|(_, pads)| pads.iter().all(|p| !p.is_empty()));
    let mut out: Vec<Station> = both.into_iter().map(|(part, pads)| (name(part), pads)).collect();
    let (mut first, mut second): (Vec<_>, Vec<_>) = single.into_iter().partition(|(_, pads)| !pads[0].is_empty());
    let middle = |(layer, i): (usize, usize)| s.copper[layer][i].bounds.middle();
    while !first.is_empty() && !second.is_empty() {
        let far = |i: usize, k: usize| {
            let (p, q) = (middle(first[i].1[0][0]), middle(second[k].1[1][0]));
            (p.0 - q.0).hypot_(p.1 - q.1)
        };
        let all = (0..first.len()).flat_map(|i| (0..second.len()).map(move |k| (i, k)));
        let (i, k) = all.min_by(|x, y| far(x.0, x.1).total_cmp(&far(y.0, y.1))).expect("both have one");
        let (mut a, mut b) = (first.remove(i), second.remove(k));
        out.push((format!("{} and {}", name(a.0), name(b.0)), [std::mem::take(&mut a.1[0]), std::mem::take(&mut b.1[1])]));
    }
    out
}

/// In the next layer something without a gap runs along with the pair. On boards with two
/// layers that is far away and carries little: there it is the ground beside the tracks that
/// counts, and tracks on the other side are no fault.
fn planes(s: &Scene, p: &NetPair, [a, b]: [&str; 2], found: Found, out: &mut Diags) {
    let layers = s.copper.len();
    if layers < 3 {
        return;
    }
    let own = |q: Point| {
        let vias = s.l.vias.iter().filter(|v| p.nets.contains(&v.net)).map(|v| ((v.x_mm, v.y_mm), v.diameter_mm / 2.0));
        let pads = s.holes.iter().filter(|h| h.net.is_some_and(|n| p.nets.contains(&n))).map(|h| {
            let r = h.shape.bounds();
            (r.middle(), (r.max.0 - r.min.0).max(r.max.1 - r.min.1) / 2.0)
        });
        vias.chain(pads).any(|(m, r)| (m.0 - q.0).hypot_(m.1 - q.1) < r + OWN_HOLE_MM)
    };
    let sheets = s.d.board.dielectrics();
    let mut open = 0.0;
    let mut first: Option<(Point, Copper)> = None;
    for t in s.l.tracks.iter().filter(|t| p.nets.contains(&t.net)) {
        // The closer one inside: it carries most of the current.
        let i = t.layer.index();
        let next = match (i.checked_sub(1), Some(i + 1).filter(|n| *n < layers)) {
            (Some(up), Some(down)) => {
                if sheets[up].mm < sheets[i].mm {
                    up
                } else {
                    down
                }
            }
            (up, down) => up.or(down).expect("a board has two layers at least"),
        };
        let areas = s.copper[next].iter().filter(|c| c.net.is_some_and(|n| s.d.nets[n].kind != NetKind::Signal));
        let areas: Vec<_> = areas.filter_map(|c| if let Form::Area(a) = &c.form { Some((c.bounds, a)) } else { None }).collect();
        let length = (t.to.0 - t.from.0).hypot_(t.to.1 - t.from.1);
        let steps = (length / STEP_MM).ceil().max(1.0);
        for k in 0..steps as u32 {
            let part = (f64::from(k) + 0.5) / steps;
            let q = (t.from.0 + part * (t.to.0 - t.from.0), t.from.1 + part * (t.to.1 - t.from.1));
            let inside = |b: &Rect| q.0 >= b.min.0 && q.0 <= b.max.0 && q.1 >= b.min.1 && q.1 <= b.max.1;
            let covered = areas.iter().any(|(b, a)| inside(b) && contains(std::slice::from_ref(a.polygon), q));
            if !covered && !own(q) {
                open += length / steps;
                first.get_or_insert((q, Copper(next as u8)));
            }
        }
    }
    if let Some(((x, y), layer)) = first {
        let layer = side(s.d.board.copper_name(layer));
        let what = format!("{a} and {b} run {} mm over nothing in {layer}, first at {x:.1} mm {y:.1} mm", short(open.max(STEP_MM)));
        let help = "keep tracks and the border between two areas away from below the pair, or lay it elsewhere".into();
        out.push(found("F027", what, help).data(json!({ "open_mm": open })));
    }
}

/// Millimetres of the first net that have the form of the pair, and all of them.
fn beside(l: &Layout, [net, other]: [NetId; 2], forms: &[(Copper, PairForm)]) -> (f64, f64) {
    let of = |n: NetId| l.tracks.iter().filter(move |t| t.net == n);
    let of_layer = |c: Copper| forms.iter().find(|(layer, _)| *layer == c).map(|(_, f)| f);
    let wide = |t: &Track| of_layer(t.layer).is_some_and(|f| (t.width_mm - f.width_mm).abs() < SAME_MM);
    let mut all = 0.0;
    // Places in the form, and the others, each with the length it stands for.
    let mut paired: Vec<(Point, f64)> = Vec::new();
    let mut others = Vec::new();
    for t in of(net) {
        let length = (t.to.0 - t.from.0).hypot_(t.to.1 - t.from.1);
        let steps = (length / STEP_MM).ceil().max(1.0);
        all += length;
        let form = of_layer(t.layer).filter(|_| wide(t));
        let good = |p: Point| {
            form.is_some_and(|form| {
                let near = of(other).filter(|o| o.layer == t.layer && wide(o));
                let apart = near.map(|o| point_segment(p, o.from, o.to)).fold(f64::MAX, f64::min);
                (apart - form.width_mm - form.gap_mm).abs() < SAME_MM
            })
        };
        let at = |k: f64| {
            let part = (k + 0.5) / steps;
            (t.from.0 + part * (t.to.0 - t.from.0), t.from.1 + part * (t.to.1 - t.from.1))
        };
        for p in (0..steps as u32).map(|k| at(f64::from(k))) {
            if good(p) { &mut paired } else { &mut others }.push((p, length / steps));
        }
    }
    let between = |p: Point| {
        let near: Vec<Point> = paired.iter().map(|(q, _)| (q.0 - p.0, q.1 - p.1)).filter(|q| q.0.hypot_(q.1) < SHORT_MM).collect();
        let short = |a: &Point, b: &Point| a.0 * b.0 + a.1 * b.1 < 0.0 && a.0.hypot_(a.1) + b.0.hypot_(b.1) <= SHORT_MM;
        near.iter().any(|a| near.iter().any(|b| short(a, b)))
    };
    let short = others.iter().filter(|(p, _)| between(*p));
    (paired.iter().chain(short).fold(0.0, |sum, (_, mm)| sum + mm), all)
}
