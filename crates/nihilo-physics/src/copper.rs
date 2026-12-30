//! Voltage lost in the copper of supply nets.

use crate::heat::by_currents;
use crate::judge;
use crate::load::{Flow, Over, currents, share};
use crate::network::Network;
use crate::sheet::{Groups, Lattice, Sheet};
use crate::stack::{Foil, foils};
use nihilo_geom::share;
use nihilo_geom::{Point, Rect, Shape, TOLERANCE_MM, copper, intersect, place, point_segment};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{
    BoardSpec, Copper, CopperName, Design, Layout, NetId, NetKind, PartClass, PartId, Paths, PinKind, PinRef, Placement, Polygon, RailDrop,
    RectMm, SimReport, ViaLoad,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

/// Annealed copper at 20 C, ohm metres, and what a kelvin adds to it.
pub(crate) const RESISTIVITY: f64 = 1.724e-8;
pub(crate) const RESISTIVITY_PER_KELVIN: f64 = 3.93e-3;
/// Average thickness of the copper in a plated hole.
pub(crate) const PLATING_MM: f64 = 0.018;

pub const CELL_MM: f64 = 0.2;
/// Cells grow on large boards so that a layer has no more than this many.
const MOST_CELLS: f64 = 200_000.0;
/// Current densities are averages over squares of this size: a sharp corner has
/// no largest value of its own.
const SMOOTH_MM: f64 = 0.5;
/// Closer to a pad or to a hole than this, the current has not spread yet.
const NEAR_PAD_MM: f64 = 1.0;
const NEAR_HOLE_MM: f64 = 0.5;

/// What the copper of every supply and of ground loses in the scenario in which it
/// loses most, and that of every signal which carries enough to warm the thinnest track. The currents of a net are those of that one scenario, so what goes
/// into a regulator and what comes out of it belong together. The tightest pin and the
/// densest copper may be those of another scenario: each limit has its own worst case.
/// Volts are lost at once, so a busy second counts for them like a scenario. Copper takes
/// longer to get warm: what it carries in such a second is told apart.
pub fn rails(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<RailDrop> {
    let worst = |(net, flows): &(NetId, Vec<Flow>)| {
        let (net, copper) = (*net, NetCopper::new(d, l, *net, CELL_MM));
        let thin = (d.nets[net].kind == NetKind::Signal).then(|| thinnest(d, l, net));
        let one = |f: &Flow| {
            // Nearly all signals carry far too little for any copper there is.
            if thin.is_some_and(|width| judge::stays_cool(d, through(f), width)) {
                return None;
            }
            let rail = Rail::new(d, l, net, &loads(f))?;
            let r = rail.report_on(&Mesh::on(&rail, copper.cut()));
            let r = RailDrop { paths: f.paths, ..r };
            Some(match f.over {
                Over::Scenario => r,
                Over::Second => RailDrop {
                    second_per_mm: r.amps_per_mm,
                    second_amps: r.dense_amps,
                    second_at: r.dense_at,
                    second_via: r.via,
                    via: None,
                    amps_per_mm: 0.0,
                    dense_amps: 0.0,
                    dense_at: None,
                    ..r
                },
            })
        };
        let all = share::each(flows, one).into_iter().flatten().reduce(|a, b| {
            let mut worst = if b.worst_volts > a.worst_volts { b } else { a };
            worst.tightest = [a, b].into_iter().filter_map(|r| r.tightest).min_by(|x, y| spare(d, net, x).total_cmp(&spare(d, net, y)));
            let dense = if judge::warmth(d, &b) > judge::warmth(d, &a) { b } else { a };
            (worst.amps_per_mm, worst.dense_amps, worst.dense_at) = (dense.amps_per_mm, dense.dense_amps, dense.dense_at);
            worst.paths = dense.paths;
            let dense = if judge::brief_warmth(d, &b) > judge::brief_warmth(d, &a) { b } else { a };
            (worst.second_per_mm, worst.second_amps, worst.second_at) = (dense.second_per_mm, dense.second_amps, dense.second_at);
            let hotter = |a: Option<ViaLoad>, b: Option<ViaLoad>| {
                [a, b].into_iter().flatten().max_by(|a, b| judge::via_load(d, a).total_cmp(&judge::via_load(d, b)))
            };
            (worst.via, worst.second_via) = (hotter(a.via, b.via), hotter(a.second_via, b.second_via));
            worst
        })?;
        let more = judge::brief_warmth(d, &all) > judge::warmth(d, &all);
        let all = if more { all } else { RailDrop { second_per_mm: 0.0, second_amps: 0.0, second_at: None, ..all } };
        let heat = |v: Option<ViaLoad>| v.map_or(0.0, |v| judge::via_load(d, &v));
        Some(if heat(all.second_via) > heat(all.via) { all } else { RailDrop { second_via: None, ..all } })
    };
    let nets: Vec<_> = currents(d, runs).into_iter().collect();
    share::each(&nets, worst).into_iter().flatten().collect()
}

/// The same rails with the temperature that their copper really gets on this board, wherever the
/// formula for a track by itself is alarmed: other copper cools it, and a short neck is no track.
pub fn warmed(d: &Design, l: &Layout, runs: &[SimReport], mut rails: Vec<RailDrop>) -> Vec<RailDrop> {
    for lasting in [false, true] {
        let alone = |r: &RailDrop| if lasting { judge::brief_warmth(d, r) } else { judge::warmth(d, r) };
        let doubtful: BTreeSet<NetId> = rails.iter().filter(|r| alone(r) > judge::WARM_K).map(|r| r.net).collect();
        if doubtful.is_empty() {
            continue;
        }
        let nets: Vec<_> = currents(d, runs).into_iter().collect();
        let heat = |(net, flows): &(NetId, Vec<Flow>)| {
            let (copper, thin) = (NetCopper::new(d, l, *net, CELL_MM), OnceLock::new());
            let warm = |f: &&Flow| doubtful.contains(net) || !judge::stays_cool(d, through(f), *thin.get_or_init(|| thinnest(d, l, *net)));
            let flows: Vec<&Flow> = flows.iter().filter(|f| lasting || f.over == Over::Scenario).filter(warm).collect();
            warmest_everywhere(share::each(&flows, |f| copper_heat_in(&copper, &loads(f))).into_iter())
        };
        let heats = share::each(&nets, heat);
        for (net, kelvin) in nets.iter().map(|x| x.0).zip(by_currents(d, l, &heats)) {
            for r in rails.iter_mut().filter(|r| r.net == net && doubtful.contains(&net)) {
                *(if lasting { &mut r.second_solved_kelvin } else { &mut r.solved_kelvin }) = Some(kelvin);
            }
        }
    }
    rails
}

/// Kelvin above the room of the warmest copper of one net with stated currents, as in
/// [`rail_drop`], when nothing else on the board makes heat. Goes into
/// [`RailDrop::solved_kelvin`].
pub fn warmed_by(d: &Design, l: &Layout, net: NetId, amps: &[(PinRef, f64)]) -> f64 {
    by_currents(d, l, &[copper_heat_at(d, l, net, amps)])[0]
}

/// At every place the heat of the scenario that makes most of it there. Nothing gets warmer in any
/// of them than all of this together makes it.
pub fn warmest_everywhere(flows: impl Iterator<Item = Vec<CopperHeat>>) -> Vec<CopperHeat> {
    let key = |h: &CopperHeat| (h.layer, h.at.0.to_bits(), h.at.1.to_bits());
    let mut most: BTreeMap<_, CopperHeat> = BTreeMap::new();
    for flow in flows {
        // A hole gives its heat to the places at which it ends, beside that of the copper there.
        let mut sums: BTreeMap<_, CopperHeat> = BTreeMap::new();
        for h in flow {
            sums.entry(key(&h)).and_modify(|s| s.watts += h.watts).or_insert(h);
        }
        for (at, h) in sums {
            let m = most.entry(at).or_insert(h);
            m.watts = m.watts.max(h.watts);
        }
    }
    most.into_values().collect()
}

/// Amperes into a net, which are those out of it.
fn through(f: &Flow) -> f64 {
    f.pins.values().filter(|a| **a > 0.0).sum()
}

fn loads(f: &Flow) -> Vec<(PinRef, f64)> {
    f.pins.iter().map(|(p, a)| (*p, *a)).collect()
}

/// Heat that a current makes in the copper around one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopperHeat {
    pub layer: Copper,
    pub at: Point,
    /// With copper as warm as the warmest room.
    pub watts: f64,
}

/// The heat of the copper of every net in the scenario in which it carries most, or, with
/// `lasting`, in its worst second as if that went on for good. A net whose currents would warm
/// the thinnest track by less than 10 K is left out. What happens once in a while adds its heat, spread over the time
/// until it may come again.
pub fn copper_heat(d: &Design, l: &Layout, runs: &[SimReport], lasting: bool) -> Vec<CopperHeat> {
    let (usual, seldom): (Vec<_>, Vec<_>) = runs.iter().partition(|r| share(d, r).is_none());
    let mut most = strongest(d, usual.into_iter(), |over| lasting || over == Over::Scenario);
    if lasting {
        for (net, flow) in strongest(d, seldom.iter().copied(), |over| over == Over::Second) {
            let more = most.get(&net).is_none_or(|f| through(&flow) > through(f));
            most.extend(more.then_some((net, flow)));
        }
    }
    let most: Vec<(NetId, Flow)> = most.into_iter().collect();
    let mut out = share::each(&most, |(net, flow)| warmed_copper(d, l, *net, flow, 1.0)).concat();
    for (r, share) in seldom.iter().filter_map(|r| Some((r, share(d, r)?))) {
        let own = strongest(d, std::iter::once(*r), |over| over == Over::Scenario);
        out.extend(own.iter().flat_map(|(net, flow)| warmed_copper(d, l, *net, flow, share)));
    }
    out
}

/// That of a scenario which happens once in a while, as long as it lasts, or the usual one of a net where that is more.
pub fn copper_heat_once(d: &Design, l: &Layout, runs: &[SimReport], scenario: &str) -> Vec<CopperHeat> {
    let usual = strongest(d, runs.iter().filter(|r| share(d, r).is_none()), |over| over == Over::Scenario);
    let mut most: BTreeMap<NetId, (Flow, f64)> = usual.into_iter().map(|(net, flow)| (net, (flow, 1.0))).collect();
    for r in runs.iter().filter(|r| r.scenario == scenario) {
        // As in [`crate::load::Once::seconds`].
        let share = r.seconds.min(1.0);
        for (net, flow) in strongest(d, std::iter::once(r), |over| over == Over::Scenario) {
            let heat = |(f, share): &(Flow, f64)| through(f).powi_(2) * share;
            let own = (flow, share);
            let more = most.get(&net).is_none_or(|x| heat(&own) > heat(x));
            most.extend(more.then_some((net, own)));
        }
    }
    let most: Vec<(NetId, (Flow, f64))> = most.into_iter().collect();
    share::each(&most, |(net, (flow, part))| warmed_copper(d, l, *net, flow, *part)).concat()
}

/// The largest current of every net among those that are asked for.
fn strongest<'a>(d: &Design, runs: impl Iterator<Item = &'a SimReport> + Clone, asked: impl Fn(Over) -> bool) -> BTreeMap<NetId, Flow> {
    let one = |(net, flows): (NetId, Vec<Flow>)| {
        let all = flows.into_iter().filter(|f| asked(f.over));
        Some((net, all.max_by(|a, b| through(a).total_cmp(&through(b)))?))
    };
    currents(d, runs).into_iter().filter_map(one).collect()
}

fn warmed_copper(d: &Design, l: &Layout, net: NetId, flow: &Flow, share: f64) -> Vec<CopperHeat> {
    if judge::stays_cool(d, through(flow), thinnest(d, l, net)) {
        return Vec::new();
    }
    let all = copper_heat_at(d, l, net, &loads(flow)).into_iter();
    all.map(|h| CopperHeat { watts: h.watts * share, ..h }).collect()
}

/// The same for one net and stated currents, as in [`rail_drop`].
pub fn copper_heat_at(d: &Design, l: &Layout, net: NetId, amps: &[(PinRef, f64)]) -> Vec<CopperHeat> {
    copper_heat_in(&NetCopper::new(d, l, net, CELL_MM), amps)
}

/// The same in copper that is cut already.
pub fn copper_heat_in(copper: &NetCopper, amps: &[(PinRef, f64)]) -> Vec<CopperHeat> {
    let Some(rail) = Rail::new(copper.d, copper.l, copper.net, amps) else { return Vec::new() };
    let mesh = Mesh::on(&rail, copper.cut());
    let volts = mesh.solve(&rail).0;
    heat_of(&mesh, &volts)
}

fn heat_of(mesh: &Mesh, volts: &[Option<f64>]) -> Vec<CopperHeat> {
    let made = |a: usize, b: usize, g: f64| volts[a].zip(volts[b]).map_or(0.0, |(a, b)| g * (a - b) * (a - b));
    let mut watts: Vec<Vec<f64>> = mesh.sheets.iter().map(|s| vec![0.0; s.pieces.len()]).collect();
    for (layer, joint, links) in mesh.ways() {
        let half = links.iter().map(|(a, b, g)| made(*a, *b, *g)).sum::<f64>() / 2.0;
        let j = &mesh.sheets[layer].joints[joint];
        [j.from, j.to].into_iter().for_each(|p| watts[layer][p] += half);
    }
    let mut out = Vec::new();
    for (layer, (sheet, watts)) in mesh.sheets.iter().zip(watts).enumerate() {
        let warm = sheet.pieces.iter().zip(watts).filter(|(_, w)| *w > 0.0);
        out.extend(warm.map(|(p, watts)| CopperHeat { layer: Copper(layer as u8), at: mesh.lattice.centre(p.cell), watts }));
    }
    // A barrel gives half of its heat to each of the layers that it joins.
    for b in &mesh.barrels {
        let [a, c] = b.nodes.map(|n| mesh.merged[n]);
        let watts = made(a, c, b.siemens) / 2.0;
        if watts > 0.0 {
            out.extend([b.above, b.above + 1].map(|layer| CopperHeat { layer: Copper(layer as u8), at: b.at, watts }));
        }
    }
    out
}

/// Width of the thinnest copper that the net may have.
fn thinnest(d: &Design, l: &Layout, net: NetId) -> f64 {
    l.tracks.iter().filter(|t| t.net == net).map(|t| t.width_mm).fold(d.board.rules.track_mm, f64::min)
}

/// Volts that a pin gets beyond the least it works with, if the source is exact and
/// ground loses nothing. Endless where the package does not say.
fn spare(d: &Design, net: NetId, (pin, lost): &(PinRef, f64)) -> f64 {
    let least = judge::least(d, *pin).zip(d.nets[net].volts);
    least.map_or(f64::INFINITY, |(min, volts)| volts.abs() - lost - min)
}

/// `amps` into pins of supply nets and of ground, positive where a pin takes
/// current out of the net. One report per net that carries any, as [`warmed`] by all of them.
pub fn rail_drop(d: &Design, l: &Layout, amps: &[(PinRef, f64)]) -> Vec<RailDrop> {
    let mut rails = rail_drop_at(d, l, amps, CELL_MM);
    if rails.iter().any(|r| judge::warmth(d, r) > judge::WARM_K) {
        let heats: Vec<_> = rails.iter().map(|r| copper_heat_at(d, l, r.net, amps)).collect();
        for (r, kelvin) in rails.iter_mut().zip(by_currents(d, l, &heats)) {
            r.solved_kelvin = Some(kelvin);
        }
    }
    rails
}

/// What [`rail_drop`] finds in the copper alone, with cells of another size to see what they do to it.
pub fn rail_drop_at(d: &Design, l: &Layout, amps: &[(PinRef, f64)], cell_mm: f64) -> Vec<RailDrop> {
    let supplies = (0..d.nets.len()).filter(|n| d.nets[*n].is_supply());
    supplies.filter_map(|net| Some(Rail::new(d, l, net, amps)?.report(cell_mm))).collect()
}

/// What [`rail_drop_at`] finds in this one net, if it is a supply, and the heat of its copper if that is `wanted` by what came out.
pub fn drop_in(
    copper: &NetCopper,
    amps: &[(PinRef, f64)],
    wanted: impl Fn(&RailDrop) -> bool,
) -> Option<(RailDrop, Option<Vec<CopperHeat>>)> {
    let rail = Rail::new(copper.d, copper.l, copper.net, amps).filter(|_| copper.d.nets[copper.net].is_supply())?;
    let mesh = Mesh::on(&rail, copper.cut());
    let (volts, flows) = mesh.solve(&rail);
    let drop = rail.told(&mesh, &volts, &flows);
    let heat = wanted(&drop).then(|| heat_of(&mesh, &volts));
    Some((drop, heat))
}

/// The copper of a net, cut into cells once for all currents that somebody asks about.
pub struct NetCopper<'a> {
    d: &'a Design,
    l: &'a Layout,
    net: NetId,
    cell_mm: f64,
    cut: OnceLock<Pieces>,
}

/// Where the cells lie, and what of each layer is in them.
#[derive(Clone)]
struct Pieces {
    lattice: Lattice,
    /// By [`nihilo_ir::Copper::index`].
    sheets: Arc<Vec<Sheet>>,
}

impl<'a> NetCopper<'a> {
    pub fn new(d: &'a Design, l: &'a Layout, net: NetId, cell_mm: f64) -> NetCopper<'a> {
        NetCopper { d, l, net, cell_mm, cut: OnceLock::new() }
    }

    fn cut(&self) -> Pieces {
        self.cut.get_or_init(|| Pieces::new(self.d, self.l, self.net, self.cell_mm)).clone()
    }
}

impl Pieces {
    fn new(d: &Design, l: &Layout, net: NetId, cell: f64) -> Pieces {
        let areas: Vec<Vec<Polygon>> = d.board.coppers().map(|layer| copper::of_net(d, l, layer, net)).collect();
        let bounds: Vec<Rect> = areas.iter().filter_map(|a| nihilo_geom::bounds(a)).collect();
        let bounds = Rect::around(bounds.iter().flat_map(|b| [b.min, b.max])).expect("placed pins have pads");
        let size = (bounds.max.0 - bounds.min.0) * (bounds.max.1 - bounds.min.1);
        let lattice = Lattice::over(bounds, cell.max((size / MOST_CELLS).sqrt()));
        let sheets = Arc::new(areas.iter().map(|a| Sheet::cut(a, &lattice)).collect());
        Pieces { lattice, sheets }
    }
}

/// How much more copper resists than at 20 C.
pub(crate) fn warmer(celsius: f64) -> f64 {
    1.0 + RESISTIVITY_PER_KELVIN * (celsius - 20.0)
}

/// Siemens of a square of copper. The board is taken to be as warm as the warmest
/// room that the device is made for.
fn sheet_siemens(d: &Design, foil: &Foil) -> f64 {
    foil.um * 1e-6 / (RESISTIVITY * warmer(d.limits.ambient_c.max))
}

/// A supply net and what flows through it.
struct Rail<'a> {
    d: &'a Design,
    l: &'a Layout,
    net: NetId,
    /// Amperes out of the net where it is used, or into ground, per pin. Negative
    /// for pins that feed it.
    loads: Vec<(PinRef, f64)>,
    /// Pins against which the others are measured.
    feeds: Vec<PinRef>,
    /// Pins at which the voltage is wanted though they carry nothing.
    probes: Vec<PinRef>,
    /// Parts of which each contact is known to be no larger than what they cover of their pads.
    exact: Vec<PartId>,
}

/// Volts of each of the `probes` above `from`, both on `net`, while `amps` flow as in
/// [`rail_drop`]. None for one that no copper connects. The current enters and leaves the parts in
/// `exact` where they touch their pads, not everywhere on them.
pub(crate) fn between_pins(
    d: &Design,
    l: &Layout,
    net: NetId,
    amps: &[(PinRef, f64)],
    from: PinRef,
    probes: &[PinRef],
    exact: &[PartId],
) -> Option<Vec<Option<f64>>> {
    let mut rail = Rail::new(d, l, net, amps)?;
    rail.probes = probes.iter().copied().chain([from]).collect();
    rail.exact = exact.to_vec();
    let mesh = Mesh::new(&rail, CELL_MM);
    let volts = mesh.solve(&rail).0;
    // Ground is solved with its currents turned round.
    let sign = if d.nets[net].kind == NetKind::Ground { -1.0 } else { 1.0 };
    let start = volts[mesh.node(from)]?;
    Some(probes.iter().map(|p| Some(sign * (volts[mesh.node(*p)]? - start))).collect())
}

impl<'a> Rail<'a> {
    fn new(d: &'a Design, l: &'a Layout, net: NetId, amps: &[(PinRef, f64)]) -> Option<Rail<'a>> {
        let placed = |r: &PinRef| l.placement(r.part).is_some();
        let sign = if d.nets[net].kind == NetKind::Ground { -1.0 } else { 1.0 };
        let mut loads: Vec<(PinRef, f64)> = Vec::new();
        for (pin, amps) in amps.iter().filter(|(r, _)| d.parts[r.part].pins[r.pin] == Some(net) && placed(r)) {
            match loads.iter_mut().find(|(r, _)| r == pin) {
                Some((_, sum)) => *sum += sign * amps,
                None => loads.push((*pin, sign * amps)),
            }
        }
        loads.retain(|(_, a)| *a != 0.0);
        let mut feeds: Vec<PinRef> = loads.iter().filter(|(_, a)| *a < 0.0).map(|(r, _)| *r).collect();
        if feeds.is_empty() {
            feeds = sources(d, net).into_iter().filter(placed).collect();
        }
        let carries = !feeds.is_empty() && loads.iter().any(|(_, a)| *a > 0.0);
        carries.then_some(Rail { d, l, net, loads, feeds, probes: Vec::new(), exact: Vec::new() })
    }

    fn report(&self, cell: f64) -> RailDrop {
        self.report_on(&Mesh::new(self, cell))
    }

    fn report_on(&self, mesh: &Mesh) -> RailDrop {
        let (volts, flows) = mesh.solve(self);
        self.told(mesh, &volts, &flows)
    }

    fn told(&self, mesh: &Mesh, volts: &[Option<f64>], flows: &[Vec<f64>]) -> RailDrop {
        let best = self.feeds.iter().filter_map(|r| volts[mesh.node(*r)]).fold(f64::NEG_INFINITY, f64::max);
        let drop = |r: PinRef| volts[mesh.node(r)].map_or(self.everything(), |v| best - v);
        let used = self.loads.iter().filter(|(_, a)| *a > 0.0);
        let worst = used.clone().map(|(r, _)| (drop(*r), *r)).fold(None, |worst: Option<(f64, PinRef)>, x| match worst {
            Some(w) if w.0 >= x.0 => Some(w),
            _ => Some(x),
        });
        let (worst_volts, at) = worst.expect("a rail has a pin that uses it");
        let tightest = used.clone().map(|(r, _)| (*r, drop(*r))).filter(|x| spare(self.d, self.net, x).is_finite());
        let tightest = tightest.min_by(|a, b| spare(self.d, self.net, a).total_cmp(&spare(self.d, self.net, b)));
        let amps = used.map(|(_, a)| a).sum();
        let (amps_per_mm, dense_at) = mesh.densest(&self.d.board, flows);
        RailDrop {
            net: self.net,
            amps,
            worst_volts,
            at,
            tightest,
            amps_per_mm,
            dense_amps: amps,
            dense_at,
            second_per_mm: 0.0,
            second_amps: 0.0,
            second_at: None,
            via: mesh.busiest_via(self.d, self.l, volts),
            second_via: None,
            solved_kelvin: None,
            second_solved_kelvin: None,
            paths: Paths::Fed,
        }
    }

    /// What a pin loses that no copper connects with the source.
    fn everything(&self) -> f64 {
        let volts = |n: usize| self.d.nets[n].volts.unwrap_or(0.0).abs();
        match self.d.nets[self.net].kind {
            NetKind::Ground => (0..self.d.nets.len()).map(volts).fold(0.0, f64::max),
            _ => volts(self.net),
        }
    }
}

/// Pins that supply a net if nobody says which do: outputs of parts on the board,
/// else the contacts through which the outside does.
fn sources(d: &Design, net: NetId) -> Vec<PinRef> {
    let has = |part: PartId, kind: PinKind| d.def(part).pins.iter().any(|p| p.kind == kind);
    let on_board = |r: &PinRef| d.def(r.part).on_board();
    let contact = |r: &PinRef| d.def(r.part).class == PartClass::Connector;
    // Nets that something outside of the board feeds.
    let fed = |n: NetId| d.pins_on(n).any(|(r, p)| p.kind == PinKind::PowerOut && !on_board(&r));
    let brings_power = |r: &PinRef| contact(r) && d.parts[r.part].pins.iter().flatten().any(|n| fed(*n));
    let pins: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(on_board).collect();
    let choose = |wanted: &dyn Fn(&PinRef) -> bool| -> Vec<PinRef> { pins.iter().copied().filter(|r| wanted(r)).collect() };
    let gives = |r: &PinRef| match d.nets[net].kind {
        // The return of a battery, not that of a regulator.
        NetKind::Ground => has(r.part, PinKind::PowerOut) && !has(r.part, PinKind::PowerIn),
        _ => d.def(r.part).pins[r.pin].kind == PinKind::PowerOut,
    };
    let choices = [choose(&gives), choose(&brings_power), choose(&contact)];
    choices.into_iter().find(|c| !c.is_empty()).unwrap_or_default()
}

/// A solid contact in the copper of one layer: all of it is at one potential.
struct Contact {
    layer: usize,
    node: usize,
    rim: Vec<Point>,
    /// How far around it the current still spreads.
    near: f64,
}

/// Where a contact lies on the way between the centres of two cells, as shares of
/// that way.
#[derive(Clone, Copy)]
struct Cut {
    layer: usize,
    joint: usize,
    from: f64,
    to: f64,
    node: usize,
}

struct Barrel {
    at: Point,
    /// The upper one of the two layers that it joins.
    above: usize,
    nodes: [usize; 2],
    siemens: f64,
    /// Which via it belongs to. A lead with its solder fills the hole of a pad.
    via: Option<usize>,
}

/// The copper of a net as a network. Nodes are its pieces layer by layer, then
/// one per pin with a current, then one per plated hole and layer.
struct Mesh {
    lattice: Lattice,
    /// By [`nihilo_ir::Copper::index`].
    sheets: Arc<Vec<Sheet>>,
    foils: Vec<Foil>,
    /// Siemens per square and layer.
    square: Vec<f64>,
    pins: Vec<PinRef>,
    contacts: Vec<Contact>,
    /// Walls of plated holes from one layer to the next.
    barrels: Vec<Barrel>,
    /// Ordered by layer, joint and place.
    cuts: Vec<Cut>,
    /// Nodes that are one by touching each other, numbered anew.
    merged: Vec<usize>,
    count: usize,
}

impl Mesh {
    fn new(rail: &Rail, cell: f64) -> Mesh {
        Mesh::on(rail, Pieces::new(rail.d, rail.l, rail.net, cell))
    }

    fn on(rail: &Rail, Pieces { lattice, sheets }: Pieces) -> Mesh {
        let (d, l) = (rail.d, rail.l);
        let mut pins: Vec<PinRef> = rail.loads.iter().map(|(r, _)| *r).chain(rail.feeds.iter().chain(&rail.probes).copied()).collect();
        pins.sort();
        pins.dedup();
        let count = sheets.iter().map(|s| s.pieces.len()).sum::<usize>() + pins.len();
        let foils = foils(&d.board);
        let square = foils.iter().map(|f| sheet_siemens(d, f)).collect();
        let (contacts, barrels) = (Vec::new(), Vec::new());
        let mut mesh = Mesh { lattice, sheets, foils, square, pins, contacts, barrels, cuts: Vec::new(), merged: Vec::new(), count };
        mesh.add_pads(d, l, &rail.exact);
        mesh.add_holes(rail);
        mesh.touch();
        mesh
    }

    fn first(&self, layer: usize) -> usize {
        self.sheets[..layer].iter().map(|s| s.pieces.len()).sum()
    }

    fn pin_node(&self, r: PinRef) -> usize {
        self.first(self.sheets.len()) + self.pins.binary_search(&r).expect("every pin with a current has a node")
    }

    fn node(&self, r: PinRef) -> usize {
        self.merged[self.pin_node(r)]
    }

    /// Pads of pins that carry current. The pin and its solder are much thicker
    /// than the copper around them.
    fn add_pads(&mut self, d: &Design, l: &Layout, exact: &[PartId]) {
        for r in self.pins.clone() {
            let at = l.placement(r.part).expect("only placed parts count");
            for pad in d.footprint(r.part).pads.iter().filter(|p| d.pad_pin(r.part, p) == Some(r)) {
                let mut rim = place::pad(at, pad).polygon(TOLERANCE_MM);
                if exact.contains(&r.part)
                    && let Some(covered) = covered(d, at, &rim)
                {
                    rim = covered;
                }
                for layer in d.board.coppers().filter(|layer| at.has_copper(pad, &d.board, *layer)) {
                    let contact = Contact { layer: layer.index(), node: self.pin_node(r), rim: rim.clone(), near: NEAR_PAD_MM };
                    self.contacts.push(contact);
                }
            }
        }
    }

    fn add_holes(&mut self, rail: &Rail) {
        for hole in copper::holes(rail.d, rail.l).iter().filter(|h| h.net == Some(rail.net) && h.plated) {
            let first = self.count;
            self.count += self.sheets.len();
            let rim = hole.shape.grown(PLATING_MM).polygon(TOLERANCE_MM);
            for layer in 0..self.sheets.len() {
                self.contacts.push(Contact { layer, node: first + layer, rim: rim.clone(), near: NEAR_HOLE_MM });
            }
            // Millimetres of wall that conduct, side by side, over the way from layer to layer.
            let wall = perimeter(&hole.shape.grown(PLATING_MM / 2.0));
            let via = if let copper::Origin::Via(i) = hole.origin { Some(i) } else { None };
            let b = hole.shape.bounds();
            let at = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
            for layer in 1..self.sheets.len() {
                let squares = wall / (self.foils[layer].depth_mm - self.foils[layer - 1].depth_mm);
                let siemens = self.square[0] * squares * PLATING_MM / self.foils[0].mm();
                self.barrels.push(Barrel { at, above: layer - 1, nodes: [first + layer - 1, first + layer], siemens, via });
            }
        }
    }

    /// Joins contacts with the pieces whose centres they cover and with each
    /// other, and finds the ways between centres that they cross.
    fn touch(&mut self) {
        let mut groups = Groups::new(self.count);
        for (i, c) in self.contacts.iter().enumerate() {
            let (sheet, first) = (&self.sheets[c.layer], self.first(c.layer));
            let bounds = Rect::around(c.rim.iter().copied()).expect("a contact has corners");
            let (columns, rows) = self.lattice.touched(&bounds.grown(self.lattice.cell));
            let mut alone = true;
            for (row, column) in rows.flat_map(|r| columns.clone().map(move |c| (r, c))) {
                let cell = row * self.lattice.columns + column;
                let centre = self.lattice.centre(cell);
                if let Some(piece) = sheet.piece_at(centre).filter(|_| inside(&c.rim, centre)) {
                    groups.join(c.node, first + piece);
                    alone = false;
                }
                for (joints, other) in sheet.neighbours(cell) {
                    let Some((from, to)) = chord(&c.rim, centre, self.lattice.centre(other)) else { continue };
                    let middle = between(centre, self.lattice.centre(other), (from + to) / 2.0);
                    let Some(piece) = sheet.piece_at(middle) else { continue };
                    for joint in joints.filter(|j| [sheet.joints[*j].from, sheet.joints[*j].to].contains(&piece)) {
                        self.cuts.push(Cut { layer: c.layer, joint, from, to, node: c.node });
                        alone = false;
                    }
                }
            }
            if alone && let Some(piece) = sheet.piece_at(between(bounds.min, bounds.max, 0.5)) {
                groups.join(c.node, first + piece);
            }
            for other in self.contacts[..i].iter().filter(|o| o.layer == c.layer && overlap(&c.rim, &o.rim)) {
                groups.join(c.node, other.node);
            }
        }
        self.cuts.sort_by(|a, b| (a.layer, a.joint).cmp(&(b.layer, b.joint)).then(a.from.total_cmp(&b.from)));
        let mut count = 0;
        self.merged = Vec::with_capacity(self.count);
        for node in 0..self.count {
            let root = groups.root(node);
            // The smallest of a group stands for it, so its number is already known.
            self.merged.push(if root == node { count } else { self.merged[root] });
            count += (root == node) as usize;
        }
        self.count = count;
    }

    /// Every way between the centres of two pieces as a chain of links, with the
    /// contacts it crosses in between. Yields layer, joint, and the links.
    fn ways(&self) -> impl Iterator<Item = (usize, usize, Vec<(usize, usize, f64)>)> + '_ {
        let mut cuts = self.cuts.iter().peekable();
        let joints = (0..self.sheets.len()).flat_map(|layer| (0..self.sheets[layer].joints.len()).map(move |j| (layer, j)));
        joints.map(move |(layer, joint)| {
            let j = &self.sheets[layer].joints[joint];
            let ends = [j.from, j.to].map(|p| self.merged[self.first(layer) + p]);
            let (mut links, mut node, mut at) = (Vec::with_capacity(1), ends[0], 0.0);
            // Contacts that end a hair before a centre must not spoil the numbers.
            let siemens = |share: f64| self.square[layer] * j.open / self.lattice.cell / share.max(0.02);
            while let Some(cut) = cuts.next_if(|c| (c.layer, c.joint) == (layer, joint)) {
                if cut.from > at {
                    links.push((node, self.merged[cut.node], siemens(cut.from - at)));
                }
                (node, at) = (self.merged[cut.node], cut.to.max(at));
            }
            if at < 1.0 {
                links.push((node, ends[1], siemens(1.0 - at)));
            }
            (layer, joint, links)
        })
    }

    /// Volts per node, none where no copper leads to a source, and the current
    /// through every joint.
    fn solve(&self, rail: &Rail) -> (Vec<Option<f64>>, Vec<Vec<f64>>) {
        let mut net = Network::new(self.count);
        let mut connected = Groups::new(self.count);
        let mut link = |a: usize, b: usize, g: f64| {
            net.link(a, b, g);
            connected.join(a, b);
        };
        self.barrels.iter().for_each(|b| link(self.merged[b.nodes[0]], self.merged[b.nodes[1]], b.siemens));
        self.ways().for_each(|(_, _, links)| links.into_iter().for_each(|(a, b, g)| link(a, b, g)));
        let feeds: Vec<usize> = rail.feeds.iter().map(|r| self.node(*r)).collect();
        let roots: Vec<usize> = feeds.iter().map(|n| connected.root(*n)).collect();
        let reached: Vec<bool> = (0..self.count).map(|n| roots.contains(&connected.root(n))).collect();
        // Far better than any copper: a source keeps its voltage.
        feeds.iter().for_each(|n| net.hold(*n, 1e4 * self.square[0], 0.0));
        let mut total = 0.0;
        for (r, amps) in rail.loads.iter().filter(|(r, a)| *a > 0.0 && reached[self.node(*r)]) {
            net.feed(self.node(*r), -amps);
            total += amps;
        }
        let mut volts = vec![0.0; self.count];
        net.solve(&mut volts, 1e-7 * total);
        let mut flows: Vec<Vec<f64>> = self.sheets.iter().map(|s| vec![0.0; s.joints.len()]).collect();
        for (layer, joint, links) in self.ways() {
            let sum: f64 = links.iter().map(|(a, b, g)| g * (volts[*a] - volts[*b])).sum();
            flows[layer][joint] = sum / links.len().max(1) as f64;
        }
        (volts.into_iter().zip(reached).map(|(v, reached)| reached.then_some(v)).collect(), flows)
    }

    /// The via that carries most, by the piece of it between two layers that carries most.
    fn busiest_via(&self, d: &Design, l: &Layout, volts: &[Option<f64>]) -> Option<ViaLoad> {
        let through = |b: &Barrel| {
            let [from, to] = b.nodes.map(|n| volts[self.merged[n]]);
            let via = &l.vias[b.via?];
            Some(ViaLoad { at: (via.x_mm, via.y_mm), drill_mm: via.drill_mm, amps: (b.siemens * (from? - to?)).abs() })
        };
        let all = self.barrels.iter().filter_map(through).filter(|v| v.amps > 0.0);
        all.reduce(|a, b| if judge::via_load(d, &b) > judge::via_load(d, &a) { b } else { a })
    }

    /// Largest current per width of copper, amperes per millimetre, for the thickness of its
    /// foil, where the current has spread out, and the place. On a net that has no such place, the
    /// largest beside its contacts.
    fn densest(&self, b: &BoardSpec, flows: &[Vec<f64>]) -> (f64, Option<(CopperName, f64, f64)>) {
        let mut largest = [(0.0f64, 0.0f64, None); 2];
        for (layer, sheet) in self.sheets.iter().enumerate() {
            let carried = carried(sheet, &flows[layer]);
            let close = self.surroundings(layer);
            for block in blocks(sheet, (SMOOTH_MM / self.lattice.cell).round().max(1.0) as usize) {
                let sum = |f: &dyn Fn(usize) -> f64| block.iter().map(|p| f(*p)).sum::<f64>();
                let (x, y) = (sum(&|p| carried[p].0), sum(&|p| carried[p].1));
                let density = x.hypot_(y) / sum(&|p| sheet.pieces[p].area);
                let strain = density / self.foils[layer].um;
                let closest = block.iter().map(|p| close[*p]).max().unwrap_or(0) as usize;
                if closest < 2 && strain > largest[closest].0 {
                    let centres = || block.iter().map(|p| self.lattice.centre(sheet.pieces[*p].cell));
                    let mean = |sum: f64| sum / block.len() as f64;
                    let (x, y) = (mean(centres().map(|c| c.0).sum()), mean(centres().map(|c| c.1).sum()));
                    largest[closest] = (strain, density, Some((b.copper_name(Copper(layer as u8)), x, y)));
                }
            }
        }
        let (_, density, at) = if largest[0].0 > 0.0 { largest[0] } else { largest[1] };
        (density, at)
    }

    /// Per piece of a layer: 2 within a contact, 1 close to one, 0 elsewhere.
    fn surroundings(&self, layer: usize) -> Vec<u8> {
        let sheet = &self.sheets[layer];
        let mut out = vec![0; sheet.pieces.len()];
        for c in self.contacts.iter().filter(|c| c.layer == layer) {
            let bounds = Rect::around(c.rim.iter().copied()).expect("a contact has corners");
            let (columns, rows) = self.lattice.touched(&bounds.grown(c.near));
            for cell in rows.flat_map(|r| columns.clone().map(move |c| r * self.lattice.columns + c)) {
                let centre = self.lattice.centre(cell);
                let away = if inside(&c.rim, centre) {
                    0.0
                } else {
                    sides(&c.rim).map(|(a, b)| point_segment(centre, a, b)).fold(f64::INFINITY, f64::min)
                };
                // A cell counts as within the contact as soon as they overlap.
                let level = if away < 0.75 * self.lattice.cell { 2 } else { (away < c.near) as u8 };
                out[sheet.pieces_of(cell)].iter_mut().for_each(|o| *o = level.max(*o));
            }
        }
        out
    }
}

/// The current of every piece times the way it takes there: the integral of the
/// current density over the piece. What enters through one joint and leaves
/// through another has gone from the middle of the one to that of the other.
fn carried(sheet: &Sheet, flows: &[f64]) -> Vec<Point> {
    let l = &sheet.lattice;
    let mut out = vec![(0.0, 0.0); sheet.pieces.len()];
    for (j, flow) in sheet.joints.iter().zip(flows) {
        for (piece, out_of, ahead) in [(j.from, *flow, l.cell / 2.0), (j.to, -flow, -l.cell / 2.0)] {
            let c = l.centre(sheet.pieces[piece].cell);
            let at = if j.upward { (j.middle - c.0, ahead) } else { (ahead, j.middle - c.1) };
            out[piece] = (out[piece].0 + out_of * at.0, out[piece].1 + out_of * at.1);
        }
    }
    out
}

/// For every piece, those that hang together with it in a square of `size` cells
/// that begins at its own cell.
fn blocks(sheet: &Sheet, size: usize) -> impl Iterator<Item = Vec<usize>> + '_ {
    let around = sheet.adjacent();
    let columns = sheet.lattice.columns;
    (0..sheet.pieces.len()).map(move |start| {
        let place = |p: usize| (sheet.pieces[p].cell % columns, sheet.pieces[p].cell / columns);
        let (x, y) = place(start);
        let mut block = vec![start];
        let mut next = 0;
        while let Some(&p) = block.get(next) {
            for &q in around.of(p) {
                let (qx, qy) = place(q as usize);
                if (x..x + size).contains(&qx) && (y..y + size).contains(&qy) && !block.contains(&(q as usize)) {
                    block.push(q as usize);
                }
            }
            next += 1;
        }
        block
    })
}

/// What the body of a part covers of one of its pads. None if that is nothing.
fn covered(d: &Design, at: &Placement, pad: &[Point]) -> Option<Vec<Point>> {
    let body = d.body(at.part);
    let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
    let shadow = place::rect(at, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
    let common = intersect(&[pad.to_vec().into()], &[shadow.polygon(TOLERANCE_MM).into()]);
    // Two convex shapes have one in common.
    common.into_iter().next().map(|p| p.outer)
}

fn between(a: Point, b: Point, share: f64) -> Point {
    (a.0 + share * (b.0 - a.0), a.1 + share * (b.1 - a.1))
}

/// Twice the area of the triangle `a`, `b`, `p`: positive with `p` on the left.
fn left_of(a: Point, b: Point, p: Point) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn sides(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

/// Of a convex ring that runs counter-clockwise.
fn inside(ring: &[Point], p: Point) -> bool {
    sides(ring).all(|(a, b)| left_of(a, b, p) >= 0.0)
}

/// The part of the way from `p` to `q` that lies in a convex ring.
fn chord(ring: &[Point], p: Point, q: Point) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (a, b) in sides(ring) {
        let (start, end) = (left_of(a, b, p), left_of(a, b, q));
        match (start >= 0.0, end >= 0.0) {
            (false, false) => return None,
            (true, true) => {}
            (false, true) => from = from.max(start / (start - end)),
            (true, false) => to = to.min(start / (start - end)),
        }
    }
    (from < to).then_some((from, to))
}

/// Whether two convex rings have a point in common: no side of either keeps them
/// apart.
fn overlap(a: &[Point], b: &[Point]) -> bool {
    let parts = |a: &[Point], b: &[Point]| sides(a).any(|(p, q)| b.iter().all(|x| left_of(p, q, *x) < 0.0));
    !parts(a, b) && !parts(b, a)
}

fn perimeter(shape: &Shape) -> f64 {
    sides(&shape.polygon(TOLERANCE_MM / 10.0)).map(|(a, b)| (b.0 - a.0).hypot_(b.1 - a.1)).sum()
}
