//! Whether every net is one piece. The answer is read from the copper: areas that hang
//! together on a layer, joined by the holes that reach through the board.

use super::fault::{Fault, Faults, Owner, list, short, side, spot};
use super::scene::{self, Form, Scene, What, closest, pad_name, pad_path};
use super::width::{Neck, necks, sturdy};
use nihilo_geom::{Indexed, Point, Shape, share};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Copper, *};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// So many pads of a piece are named.
const NAMED: usize = 4;

/// What touches each other in one net.
struct Net<'a> {
    s: &'a Scene<'a>,
    /// Areas that do not overlap, each on its layer.
    areas: Vec<(Copper, Polygon)>,
    /// Pads by part and index, vias by index, with their middle and the areas they are in.
    pads: Vec<((PartId, usize), Point, Vec<usize>)>,
    /// To which group an area belongs: the first area of the group.
    root: Vec<usize>,
}

impl<'a> Net<'a> {
    fn new(s: &'a Scene<'a>, net: NetId, areas: Vec<Vec<Polygon>>) -> Net<'a> {
        let layers = s.d.board.coppers().zip(areas);
        let areas: Vec<(Copper, Polygon)> = layers.flat_map(|(layer, own)| own.into_iter().map(move |p| (layer, p))).collect();
        // The areas around a point.
        let fast: Vec<(Copper, Indexed)> = areas.iter().map(|(layer, p)| (*layer, Indexed::new(p))).collect();
        let at = |p: Point, on: &dyn Fn(Copper) -> bool| -> Vec<usize> {
            (0..fast.len()).filter(|i| on(fast[*i].0) && fast[*i].1.contains(p)).collect()
        };
        let mut pads = Vec::new();
        for p in &s.l.placements {
            for (i, pad) in s.d.footprint(p.part).pads.iter().enumerate() {
                if s.d.pad_net(p.part, pad) == Some(net) && pad.kind != PadKind::Npth {
                    let middle = p.apply((pad.x, pad.y));
                    pads.push(((p.part, i), middle, at(middle, &|layer| p.has_copper(pad, &s.d.board, layer))));
                }
            }
        }
        let vias = s.l.vias.iter().filter(|v| v.net == net).map(|v| at((v.x_mm, v.y_mm), &|_| true));
        let joined: Vec<Vec<usize>> = vias.chain(pads.iter().map(|p| p.2.clone())).collect();
        drop(fast);
        let root = (0..areas.len()).collect();
        let mut n = Net { s, areas, pads, root };
        joined.iter().for_each(|on| n.join(on));
        n
    }

    fn find(&self, mut i: usize) -> usize {
        while self.root[i] != i {
            i = self.root[i];
        }
        i
    }

    fn join(&mut self, all: &[usize]) {
        for w in all.windows(2) {
            let (a, b) = (self.find(w[0]), self.find(w[1]));
            self.root[a.max(b)] = a.min(b);
        }
    }

    /// Groups of areas. Pads that are in no area make a group without one.
    fn pieces(&self) -> Vec<Piece> {
        let mut pieces: BTreeMap<usize, Piece> = BTreeMap::new();
        for i in 0..self.areas.len() {
            pieces.entry(self.find(i)).or_default().areas.push(i);
        }
        let mut lost = Vec::new();
        for (k, (_, _, on)) in self.pads.iter().enumerate() {
            match on.first() {
                Some(i) => pieces.get_mut(&self.find(*i)).expect("every area is in a group").pads.push(k),
                None => lost.push(Piece { areas: Vec::new(), pads: vec![k] }),
            }
        }
        pieces.into_values().chain(lost).collect()
    }
}

fn name_of(net: &Net, layer: Copper) -> CopperName {
    net.s.d.board.copper_name(layer)
}

#[derive(Clone, Debug, Default)]
struct Piece {
    /// Indices in [`Net::areas`] and [`Net::pads`].
    areas: Vec<usize>,
    pads: Vec<usize>,
}

/// What was found out about the nets of a layout, for the next one that differs from it in a few places: a net whose copper has not
/// changed is not looked at again, nor is a layer of one that has. Of one design, with its parts where they are.
#[derive(Default)]
pub struct Seen(Vec<Vec<Look>>);

/// So many layouts back: one is tried, and where it is wrong the next starts from the one before.
const BACK: usize = 2;

/// A net as it was, and what came of it.
struct Look {
    /// By layer.
    copper: Vec<Vec<Bit>>,
    unrouted: Vec<Unrouted>,
    laid: Vec<Arc<Laid>>,
    faults: Vec<Fault>,
    whole: Diags,
}

/// The copper of a net on a layer.
struct Laid {
    joined: Vec<Polygon>,
    necks: Vec<Neck>,
    sturdy: Vec<Polygon>,
}

/// A piece of copper without its place in the lists of the layout, which others move.
#[derive(Clone, PartialEq)]
enum Bit {
    Pad(PartId, usize, Shape),
    Track(Shape),
    Via(Shape),
    Spot(Shape),
    Area(Polygon),
}

impl Bit {
    fn new(c: &scene::Copper) -> Bit {
        match (&c.form, c.what) {
            (Form::Area(a), _) => Bit::Area(a.polygon.clone()),
            (Form::Solid(s), What::Pad(part, i)) => Bit::Pad(part, i, s.clone()),
            (Form::Solid(s), What::Track(_)) => Bit::Track(s.clone()),
            (Form::Solid(s), What::Spot(_)) => Bit::Spot(s.clone()),
            (Form::Solid(s), What::Via(_) | What::Area(..)) => Bit::Via(s.clone()),
        }
    }

    fn is(&self, c: &scene::Copper) -> bool {
        match (self, &c.form, c.what) {
            (Bit::Area(p), Form::Area(a), _) => p == a.polygon,
            (Bit::Pad(part, i, s), Form::Solid(x), What::Pad(p, k)) => (*part, *i) == (p, k) && s == x,
            (Bit::Track(s), Form::Solid(x), What::Track(_))
            | (Bit::Via(s), Form::Solid(x), What::Via(_))
            | (Bit::Spot(s), Form::Solid(x), What::Spot(_)) => s == x,
            _ => false,
        }
    }
}

fn is_same(was: &[Bit], now: &[&scene::Copper]) -> bool {
    was.len() == now.len() && was.iter().zip(now).all(|(a, b)| a.is(b))
}

/// Something to work out about a net on a layer.
enum Part {
    Joined(Vec<Polygon>, Vec<Neck>),
    Sturdy(Vec<Polygon>),
}

impl Seen {
    pub fn check(&mut self, s: &Scene, out: &mut Faults, whole: &mut Diags) {
        let layers = s.copper.len();
        self.0.resize_with(s.d.nets.len(), Vec::new);
        let mut own: Vec<Vec<Vec<&scene::Copper>>> = vec![vec![Vec::new(); layers]; s.d.nets.len()];
        for (layer, all) in s.copper.iter().enumerate() {
            for c in all {
                if let Some(net) = c.net {
                    own[net][layer].push(c);
                }
            }
        }
        let unrouted = |net: NetId| s.l.unrouted.iter().filter(move |u| u.net == net);
        let fresh: Vec<NetId> = (0..own.len())
            .filter(|net| {
                let looks = &mut self.0[*net];
                let same = |x: &Look| x.unrouted.iter().eq(unrouted(*net)) && x.copper.iter().zip(&own[*net]).all(|(a, b)| is_same(a, b));
                let known = looks.iter().position(same);
                // The one that was of use last stays longest.
                known.into_iter().for_each(|i| looks[..=i].rotate_right(1));
                known.is_none()
            })
            .collect();
        let laid = |net: NetId, layer: usize| {
            let known = self.0[net].iter().find(|x| is_same(&x.copper[layer], &own[net][layer]));
            known.map(|x| x.laid[layer].clone())
        };
        let mut laid: BTreeMap<(NetId, usize), Option<Arc<Laid>>> =
            fresh.iter().flat_map(|net| (0..layers).map(move |k| (*net, k))).map(|at| (at, laid(at.0, at.1))).collect();
        let missing = laid.iter().filter(|(_, x)| x.is_none()).map(|(at, _)| *at);
        let mut tasks: Vec<(NetId, usize, bool)> = missing.flat_map(|(net, k)| [(net, k, false), (net, k, true)]).collect();
        // The largest first, or it is waited for at the end.
        let size = |c: &&scene::Copper| if let Form::Area(a) = &c.form { a.edges.len() } else { 1 };
        tasks.sort_by_key(|(net, k, _)| std::cmp::Reverse(own[*net][*k].iter().map(size).sum::<usize>()));
        let parts = share::each(&tasks, |(net, k, is_sturdy)| {
            let own = &own[*net][*k];
            if *is_sturdy {
                return Part::Sturdy(sturdy(s, own));
            }
            let joined = scene::joined(own);
            let necks = necks(s, own, &joined);
            Part::Joined(joined, necks)
        });
        let mut halves: BTreeMap<(NetId, usize), Laid> = BTreeMap::new();
        for ((net, k, _), part) in tasks.into_iter().zip(parts) {
            let one = halves.entry((net, k)).or_insert_with(|| Laid { joined: Vec::new(), necks: Vec::new(), sturdy: Vec::new() });
            match part {
                Part::Joined(joined, necks) => (one.joined, one.necks) = (joined, necks),
                Part::Sturdy(sturdy) => one.sturdy = sturdy,
            }
        }
        halves.into_iter().for_each(|(at, one)| *laid.entry(at).or_default() = Some(Arc::new(one)));
        let looks = share::each(&fresh, |net| {
            let laid: Vec<Arc<Laid>> = (0..layers).filter_map(|k| laid[&(*net, k)].clone()).collect();
            let (faults, whole) = look(s, *net, &laid);
            let copper = own[*net].iter().map(|all| all.iter().map(|c| Bit::new(c)).collect()).collect();
            Look { copper, unrouted: unrouted(*net).cloned().collect(), laid, faults, whole }
        });
        for (net, look) in fresh.into_iter().zip(looks) {
            self.0[net].insert(0, look);
            self.0[net].truncate(BACK);
        }
        for look in self.0.iter().filter_map(|x| x.first()) {
            look.faults.iter().for_each(|f| out.add(f.clone()));
            whole.extend(look.whole.clone());
        }
    }
}

/// Whether a net is one piece, and where it is so only by a neck.
fn look(s: &Scene, net: NetId, laid: &[Arc<Laid>]) -> (Vec<Fault>, Diags) {
    let (mut faults, mut whole) = (Vec::new(), Diags::default());
    let thin: Vec<(Copper, &Neck)> = s.d.board.coppers().zip(laid).flat_map(|(l, x)| x.necks.iter().map(move |n| (l, n))).collect();
    let full = Net::new(s, net, laid.iter().map(|x| x.joined.clone()).collect());
    let sturdy = Net::new(s, net, laid.iter().map(|x| x.sturdy.clone()).collect());
    let (apart, hanging) = (full.pieces(), sturdy.pieces());
    // Pieces that only a neck joins do not count as joined.
    let torn = hanging.len() > apart.len();
    for (layer, n) in &thin {
        faults.push(neck(s, net, *layer, n, torn));
    }
    let missing = unrouted(&full, &apart, net);
    let left = apart.len() - missing.joined;
    whole.extend(missing.found);
    if left > 1 {
        whole.push(in_pieces(&full, &apart, net, &missing.ends));
    } else if torn && thin.is_empty() {
        whole.push(by_a_thread(&sturdy, &hanging, net));
    }
    (faults, whole)
}

/// Pins that are to take their voltage at one other pin. Without the pads of that one the copper
/// of such a pin is alone, or the current of others falsifies what it measures.
pub fn taps(s: &Scene, out: &mut Diags) {
    let (d, l) = (s.d, s.l);
    for t in &d.taps {
        let Some(net) = d.parts[t.pin.part].pins[t.pin.pin] else { continue };
        let Some(there) = l.placement(t.at.part) else { continue };
        let pads: Vec<&Pad> = d.footprint(t.at.part).pads.iter().filter(|p| d.pad_pin(t.at.part, p) == Some(t.at)).collect();
        let without = |layer: Copper| {
            let here = pads.iter().filter(|p| there.has_copper(p, &d.board, layer));
            let cut: Vec<Polygon> = here.map(|p| nihilo_geom::place::pad(there, p).polygon(nihilo_geom::TOLERANCE_MM).into()).collect();
            nihilo_geom::subtract(&s.of_net(layer, net), &cut)
        };
        let rest = Net::new(s, net, d.board.coppers().map(without).collect());
        let pin_of = |k: &usize| {
            let (part, i) = rest.pads[*k].0;
            d.pad_pin(part, &d.footprint(part).pads[i])
        };
        let (own, away) = (Some(t.pin), Some(t.at));
        let pieces = rest.pieces();
        let around = pieces.iter().filter(|p| p.pads.iter().any(|k| pin_of(k) == own)).flat_map(|p| &p.pads);
        let mut others: Vec<String> =
            around.filter_map(pin_of).filter(|p| Some(*p) != own && Some(*p) != away).map(|p| d.pin_path(p)).collect();
        others.sort();
        others.dedup();
        if others.is_empty() {
            continue;
        }
        let (pin, at) = (d.pin_path(t.pin), d.pin_path(t.at));
        let text = format!("{pin} is to take its voltage at {at} alone, but its copper reaches {} on another way", list(&others, NAMED));
        let help =
            format!("lay a track from {pin} to the pad of {at} that touches no other copper of {}, areas included", d.nets[net].name);
        out.push(Diag::error("F024", text).about(pin).about(at).at_opt(t.origin.as_ref()).help(help).data(json!({ "reaches": others })));
    }
}

fn neck(s: &Scene, net: NetId, layer: Copper, n: &Neck, torn: bool) -> Fault {
    let (name, must) = (&s.d.nets[net].name, s.d.board.rules.track_mm);
    let near = s.copper[layer.index()].iter().filter(|c| c.net == Some(net));
    let near = near.filter(|c| c.gap_to(&nihilo_geom::Shape::disc(n.at(), 0.0), 0.05).is_some());
    let mut parts: Vec<String> = near.map(|c| s.name(c)).collect();
    parts.sort();
    parts.dedup();
    Fault {
        code: "F014",
        rule: "neck",
        owners: vec![Owner::Wires(net)],
        text: match &parts[..] {
            [_, _, ..] => format!("the copper of {name} narrows to {} mm between {}", short(n.mm), list(&parts, 3)),
            _ => format!("the copper of {name} narrows to {} mm", short(n.mm)),
        },
        at: n.at(),
        layer: Some(s.d.board.copper_name(layer)),
        mm: Some((n.mm, must)),
        help: match torn {
            true => format!("widen it or go around: narrower copper does not count, and without it {name} is in pieces"),
            false => "let the round end of a track lie in the pad; close or widen the neck of an area".into(),
        },
        subject: vec![name.clone()],
    }
}

/// What the layout itself says is missing.
struct Missing {
    found: Diags,
    /// How many pieces the missing connections would join.
    joined: usize,
    /// The ends of the connections, to know what has been told.
    ends: Vec<Point>,
}

fn unrouted(net: &Net, pieces: &[Piece], id: NetId) -> Missing {
    let (d, l) = (net.s.d, net.s.l);
    let mut out = Missing { found: Diags::default(), joined: 0, ends: Vec::new() };
    // Pieces that are told to be apart count as joined from then on.
    let mut root: Vec<usize> = (0..pieces.len()).collect();
    let find = |root: &[usize], mut i: usize| {
        while root[i] != i {
            i = root[i];
        }
        i
    };
    let mut open: Vec<(&Unrouted, String, String)> = Vec::new();
    // Copper alone has no ends either.
    let bare = net.pads.is_empty();
    let mut idle = 0;
    for u in l.unrouted.iter().filter(|u| u.net == id) {
        if bare {
            idle += 1;
            continue;
        }
        let ((a, from), (b, to)) = (closest_pad(net, pieces, u.from), closest_pad(net, pieces, u.to));
        let (ra, rb) = (find(&root, a), find(&root, b));
        if a == b {
            idle += 1;
        } else {
            open.push((u, from, to));
            out.ends.extend([u.from, u.to]);
        }
        if ra != rb {
            root[ra.max(rb)] = ra.min(rb);
            out.joined += 1;
        }
    }
    let name = &d.nets[id].name;
    if let Some((u, from, to)) = open.first() {
        let more =
            if open.len() > 1 { format!(", and {} more connections of this net are missing", open.len() - 1) } else { String::new() };
        let length = (u.from.0 - u.to.0).hypot_(u.from.1 - u.to.1);
        let mut text = format!("{name} is not connected from {from} at {} to {to} at {}{more}", spot(u.from, None), spot(u.to, None));
        text += &open.iter().find_map(|(u, ..)| u.obstacle.as_ref()).map_or(String::new(), |o| in_the_way(d, o));
        let ways: Vec<_> =
            open.iter().map(|(u, a, b)| json!({ "from": u.from, "to": u.to, "between": [a, b], "obstacle": u.obstacle })).collect();
        let mut help = String::from("give the net more room: move parts apart, or let a part turn or change sides");
        if let Some(rules) = d.board.finer() {
            help += &format!("; finer copper that costs no more: `{}`", rules.words());
        }
        out.found.push(Diag::error("F002", text).about(name.clone()).help(help).data(json!({ "missing": ways, "length_mm": length })));
    }
    if idle > 0 {
        let why = if bare { "but has no pad on the board" } else { "where it is connected" };
        let text = format!("the layout is damaged: {name} is listed as not connected {why}");
        out.found.push(Diag::error("F003", text).about(name.clone()).help("make the layout again").data(json!({ "count": idle })));
    }
    out
}

/// Where a way would first meet others, and whom.
fn in_the_way(d: &Design, o: &Obstacle) -> String {
    const NAMED: usize = 4;
    // Whatever a layout from outside claims here.
    let names: Vec<&str> = o.nets.iter().filter_map(|n| d.nets.get(*n)).map(|n| n.name.as_str()).collect();
    let place = spot(o.at, o.layer.map(|c| d.board.copper_name(c)));
    match names.as_slice() {
        [] => "; pads, holes, keep-outs and the edge leave no way".into(),
        [one] => format!("; {one} is in the way at {}", place),
        [some @ .., last] if some.len() < NAMED => {
            format!("; {} and {last} are in the way, the first at {}", some.join(", "), place)
        }
        all => format!("; {} and {} more nets are in the way, the first at {}", all[..NAMED].join(", "), all.len() - NAMED, place),
    }
}

/// The piece whose pad is closest to a point, and the name of the pad.
fn closest_pad(net: &Net, pieces: &[Piece], p: Point) -> (usize, String) {
    let all = pieces.iter().enumerate().flat_map(|(i, x)| x.pads.iter().map(move |k| (i, *k)));
    let far = |k: usize| (net.pads[k].1.0 - p.0).hypot_(net.pads[k].1.1 - p.1);
    let best = all.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
    best.map_or((0, "nothing".into()), |(i, k)| (i, pad_name(net.s.d, net.pads[k].0.0, net.pads[k].0.1)))
}

/// One finding for a net that is in pieces, however many there are.
fn in_pieces(net: &Net, pieces: &[Piece], id: NetId, told: &[Point]) -> Diag {
    let d = net.s.d;
    let name = &d.nets[id].name;
    let order = by_size(pieces);
    let names = distinct_names(net, pieces);
    let title = |p: &Piece| -> String {
        let mut pads: Vec<String> = p.pads.iter().map(|k| names[*k].clone()).collect();
        pads.dedup();
        match pads.is_empty() {
            true => {
                let (layer, area) = &net.areas[p.areas[0]];
                format!("copper without a pad at {}", spot(area.outer[0], Some(name_of(net, *layer))))
            }
            false => list(&pads, NAMED),
        }
    };
    let titles: Vec<String> = order.iter().map(|p| title(p)).collect();
    let shown = titles.len().min(NAMED);
    let more = if titles.len() > shown { format!("; {} more", titles.len() - shown) } else { String::new() };
    let text = format!("{name} is in {} pieces: {}{more}", pieces.len(), titles[..shown].join("; "));
    let ways: Vec<Way> = order[1..].iter().filter_map(|p| shortest(net, p, &order, true)).collect();
    let mut diag = Diag::error("F015", text).about(name.clone());
    for p in order.iter().flat_map(|p| &p.pads) {
        let path = pad_path(d, net.pads[*p].0.0, net.pads[*p].0.1);
        if !diag.subject.contains(&path) {
            diag = diag.about(path);
        }
    }
    if let Some(w) = ways.first() {
        let how = match (&w.from.1, &w.to.1) {
            (a, b) if a == b => format!("on {}", side(name_of(net, *a))),
            (a, _) => format!("from {} through a via", side(name_of(net, *a))),
        };
        let help = format!("connect {} with {}, {} mm {how}", spot(w.from.0, None), spot(w.to.0, None), short(w.mm));
        diag = diag.help(help);
    }
    let ways: Vec<_> = ways
        .iter()
        .map(|w| json!({ "from": w.from.0, "to": w.to.0, "layers": [name_of(net, w.from.1), name_of(net, w.to.1)], "mm": w.mm }))
        .collect();
    let pieces: Vec<Vec<String>> =
        order.iter().map(|p| p.pads.iter().map(|k| pad_name(d, net.pads[*k].0.0, net.pads[*k].0.1)).collect()).collect();
    diag.data(json!({ "pieces": pieces, "ways": ways, "listed_as_missing": told.len() / 2 }))
}

/// What to call each pad: the pin, unless other pads of that pin are in another piece.
fn distinct_names(net: &Net, pieces: &[Piece]) -> Vec<String> {
    let short = |k: usize| pad_path(net.s.d, net.pads[k].0.0, net.pads[k].0.1);
    let long = |k: usize| pad_name(net.s.d, net.pads[k].0.0, net.pads[k].0.1);
    let mut names: Vec<String> = (0..net.pads.len()).map(short).collect();
    for more in [&long as &dyn Fn(usize) -> String, &|k| format!("{} at {}", long(k), spot(net.pads[k].1, None))] {
        let mut homes: BTreeMap<&String, BTreeSet<usize>> = BTreeMap::new();
        for (i, k) in pieces.iter().enumerate().flat_map(|(i, p)| p.pads.iter().map(move |k| (i, *k))) {
            homes.entry(&names[k]).or_default().insert(i);
        }
        let shared: Vec<usize> = (0..names.len()).filter(|k| homes[&names[*k]].len() > 1).collect();
        shared.into_iter().for_each(|k| names[k] = more(k));
    }
    names
}

/// The piece with most pads is the net; the others are what is missing from it.
fn by_size(pieces: &[Piece]) -> Vec<&Piece> {
    let mut order: Vec<&Piece> = pieces.iter().collect();
    order.sort_by_key(|p| std::cmp::Reverse(p.pads.len()));
    order
}

struct Way {
    from: (Point, Copper),
    to: (Point, Copper),
    mm: f64,
}

/// The shortest way from one piece to any other, straight through whatever is there and,
/// if `down`, through the board.
fn shortest(net: &Net, piece: &Piece, all: &[&Piece], down: bool) -> Option<Way> {
    let rims = |p: &Piece| -> Vec<(Copper, Vec<Point>)> {
        let areas = p.areas.iter().map(|i| (net.areas[*i].0, net.areas[*i].1.outer.clone()));
        areas.collect()
    };
    let mine = rims(piece);
    let mut best: Option<Way> = None;
    for other in all.iter().filter(|o| !std::ptr::eq(**o, piece)) {
        for (to_layer, to) in rims(other) {
            let to = Polygon::from(to);
            let there = Indexed::new(&to);
            for (layer, from) in mine.iter().filter(|m| down || m.0 == to_layer) {
                for i in 0..from.len() {
                    let (a, b) = (from[i], from[(i + 1) % from.len()]);
                    // Only what is closer than the best so far matters.
                    let reach = best.as_ref().map_or(net.s.d.board.width_mm + net.s.d.board.height_mm, |w| w.mm);
                    let around = nihilo_geom::Rect::around([a, b]).expect("two points").grown(reach);
                    for (c, e) in there.near(&around) {
                        let (p, q) = closest(a, b, c, e);
                        let mm = (p.0 - q.0).hypot_(p.1 - q.1);
                        if best.as_ref().is_none_or(|w| mm < w.mm) {
                            best = Some(Way { from: (p, *layer), to: (q, to_layer), mm });
                        }
                    }
                }
            }
        }
    }
    best
}

/// For necks that are no fault by themselves, such as the rims of a pinhole, where there is
/// nothing else. `net` holds what is left of the copper without them.
fn by_a_thread(net: &Net, pieces: &[Piece], id: NetId) -> Diag {
    let (name, must) = (&net.s.d.nets[id].name, net.s.d.board.rules.track_mm);
    let order = by_size(pieces);
    let ways = order[1..].iter().filter_map(|p| shortest(net, p, &order, false));
    let places: Vec<(Point, Copper)> = ways.map(|w| (((w.from.0.0 + w.to.0.0) / 2.0, (w.from.0.1 + w.to.0.1) / 2.0), w.from.1)).collect();
    let first = places.first().map_or(String::new(), |(p, layer)| format!(" at {}", spot(*p, Some(name_of(net, *layer)))));
    let n = pieces.len();
    let text = format!("{name} hangs together only by copper narrower than {} mm{first}; without that it is in {n} pieces", short(must));
    let mut data = json!({
        "pieces": n,
        "must_mm": must,
        "places": places.iter().map(|(at, layer)| json!({ "at": at, "layer": name_of(net, *layer) })).collect::<Vec<_>>(),
    });
    if let Some((at, layer)) = places.first() {
        data["at"] = json!(at);
        data["layer"] = json!(name_of(net, *layer));
    }
    Diag::error("F015", text).about(name.clone()).help("widen the narrow places, or let the copper overlap further").data(data)
}

#[cfg(test)]
mod tests {
    use crate::cost::unlike_quoted;
    use nihilo_lang::{Project, compile};

    /// The hint can be written into the source as it stands, is finer, and costs no more.
    #[test]
    fn finer_rules_are_free() {
        let board = |rules: &str| {
            let mut project = Project::detached();
            let source = format!(
                "use passive\ndevice Two {{ net GND ground\n net A\n A -- a: Res(1k) -- GND\n A -- b: Res(1k) -- GND\n board {{ size 30mm x 30mm; {rules}; test-points none }} }}"
            );
            project.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&project);
            c.design.unwrap_or_else(|| panic!("{rules}: {:?}", c.diags)).board
        };
        for usual in ["layers 2", "copper 70um; rules { track 0.2mm }", "thickness 2mm; rules { via 0.8mm drill 0.4mm }"] {
            let b = board(usual);
            let better = b.finer().expect(usual).words();
            let with = board(&format!("{}; {better}", usual.split("; rules").next().unwrap()));
            assert!(with.rules.track_mm <= b.rules.track_mm && with.rules.via_mm < b.rules.via_mm, "{usual}: {better}");
            assert_eq!(unlike_quoted(&with).len(), unlike_quoted(&b).len(), "{usual}: {better}");
            assert_eq!(with.finer(), None, "{usual}: {better}");
        }
    }
}
