//! Currents and voltages that a run has shown, where the source tells of none or of less.

use nihilo_geom::classes::{self, Between};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The most that one part puts into a net or takes from it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Most {
    pub net: NetId,
    pub part: PartId,
    pub amps: f64,
}

/// What runs have shown. Two digits of every number, rounded up, so that a run which differs a
/// little gives the same board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub nets: Vec<(NetId, f64)>,
    pub most: Vec<Most>,
    /// The voltage farthest from ground, of nets that get high ones. Or how far a net gets from another, where neither of the two is
    /// high by itself: a supply of 29 V and one that swings to -9 V.
    #[serde(default)]
    pub volts: Vec<(NetId, f64)>,
    /// What each part puts into ground, or takes from it as a negative number, where that is more than any track carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ground: Vec<Most>,
}

impl Shown {
    /// From `nihilo_physics::demands`. The larger of a run and of what the source states counts, and
    /// where it states something, any part may take all of it: somebody has thought about more than
    /// was simulated. Ground is an area anyway, and no room is set aside for it. But others may cut that to a neck, so what flows through it
    /// is told part by part.
    pub fn by(d: &Design, runs: &[SimReport]) -> Shown {
        let mut s = Shown { volts: high_volts(d, runs), ground: through_ground(d, runs), ..Shown::default() };
        let demands = nihilo_physics::demands(d, runs);
        for x in demands.iter().filter(|x| x.net != d.ground) {
            let (amps_shown, said) = (amps(d, x.width_mm), d.nets[x.net].class.amps);
            if said.is_some_and(|said| said >= amps_shown) {
                continue;
            }
            s.nets.push((x.net, amps_shown));
            if said.is_some() {
                continue;
            }
            for (pin, width) in &x.pins {
                let amps = amps(d, *width);
                match s.most.iter_mut().find(|m| (m.net, m.part) == (x.net, pin.part)) {
                    Some(m) => m.amps += amps,
                    None => s.most.push(Most { net: x.net, part: pin.part, amps }),
                }
            }
        }
        s
    }

    /// All that flows into ground, or nothing where that is no more than any track carries.
    pub fn through_ground(&self) -> f64 {
        self.ground.iter().map(|m| m.amps.max(0.0)).sum()
    }

    /// What the board is laid out for: these voltages, too. The rules do not hold it to them, for
    /// `nihilo_physics::spacings` does, and knows how far each net really goes.
    pub fn laid_for(&self, d: &Design) -> Design {
        let mut d = self.stated(d);
        self.volts.iter().for_each(|(net, volts)| d.nets[*net].class.peak_volts = Some(*volts));
        d
    }

    /// The design as if the source had stated these currents.
    pub fn stated(&self, d: &Design) -> Design {
        let mut d = d.clone();
        self.nets.iter().for_each(|(net, amps)| d.nets[*net].class.amps = Some(*amps));
        d
    }
}

/// Two digits of every number, and what goes in comes out again.
fn through_ground(d: &Design, runs: &[SimReport]) -> Vec<Most> {
    /// Of all that flows. The supply currents of small chips change nothing.
    const LITTLE: f64 = 0.01;
    let mut out: Vec<Most> = Vec::new();
    for (pin, amps) in nihilo_physics::lasting_loads(d, runs, d.ground) {
        match out.iter_mut().find(|m| m.part == pin.part) {
            Some(m) => m.amps += amps,
            None => out.push(Most { net: d.ground, part: pin.part, amps }),
        }
    }
    out.retain(|m| d.def(m.part).on_board());
    let sum = |all: &[Most], sign: f64| all.iter().map(|m| (m.amps * sign).max(0.0)).sum::<f64>();
    let all = sum(&out, 1.0);
    out.retain(|m| m.amps.abs() > LITTLE * all);
    out.iter_mut().for_each(|m| m.amps = two_digits(m.amps.abs()).copysign(m.amps));
    let (into, out_of) = (sum(&out, 1.0), sum(&out, -1.0));
    if into == 0.0 || out_of == 0.0 {
        return Vec::new();
    }
    out.iter_mut().filter(|m| m.amps < 0.0).for_each(|m| m.amps *= into / out_of);
    out
}

fn high_volts(d: &Design, runs: &[SimReport]) -> Vec<(NetId, f64)> {
    let seen = |net: NetId| {
        let all = runs.iter().flat_map(|r| &r.nodes).filter_map(|n| n.nets.get(net));
        all.flat_map(|n| [n.min_volts, n.max_volts]).fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a })
    };
    // What only things beside the board share, such as the torque of a brake, has no copper on it.
    let on_board = |n: &NetId| d.nets[*n].pins.iter().any(|pin| d.def(pin.part).on_board());
    let nets = (0..d.nets.len()).filter(|n| *n != d.ground && on_board(n)).map(|n| (n, volts_up(seen(n).abs()).copysign(seen(n))));
    let said = |n: NetId| d.nets[n].reaches_volts().unwrap_or(0.0).abs();
    let mut out: Vec<(NetId, f64)> = nets.filter(|(n, volts)| volts.abs() > classes::HIGH_VOLTS && volts.abs() > said(*n)).collect();

    // The rest keep their distance from those anyway. Of two others with too much between them the one that gets lower keeps it.
    let low = |n: NetId| runs.iter().flat_map(|r| &r.nodes).filter_map(|x| x.nets.get(n)).map(|x| x.min_volts).fold(0.0, f64::min);
    let is_high = |n: &NetId| said(*n) > classes::HIGH_VOLTS || out.iter().any(|o| o.0 == *n);
    let mut others: Vec<NetId> = (0..d.nets.len()).filter(|n| *n != d.ground && on_board(n) && !is_high(n)).collect();
    others.sort_by(|a, b| low(*a).total_cmp(&low(*b)));
    while !others.is_empty() {
        let net = others.remove(0);
        let volts = others.iter().map(|o| nihilo_physics::volts_between(runs, net, *o).1).fold(0.0, f64::max);
        if volts > classes::HIGH_VOLTS {
            out.push((net, volts_up(volts)));
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

/// Pads of a part on one net with less copper mostly only listen, or belong to a small capacitor,
/// square millimetres.
const CONTACT_MM2: f64 = 1.5;

/// Copper through which a large current gets from a part into a net: where there is much of it, and
/// where the part is made for more than a track for supplies carries, however small its pads are.
/// What is wired to the board, or stands beside it in a simulation, has none.
pub fn contact_mm2(d: &Design, part: PartId, net: NetId) -> Option<f64> {
    if !d.def(part).on_board() {
        return None;
    }
    let pads = d.footprint(part).pads.iter().filter(|p| d.pad_net(part, p) == Some(net));
    let much = |amps: f64| classes::is_solid(&d.board, &NetClass { amps: Some(amps), ..NetClass::default() });
    let copper: f64 = pads.map(|p| p.w * p.h).sum();
    Some(copper).filter(|mm2| *mm2 >= CONTACT_MM2 || *mm2 > 0.0 && rated_amps(d, part, net).is_some_and(much))
}

/// The pins of a part on a net, by the places at which current may come in and leave again: holes for wires, and contacts of a connector, are one
/// place unless the source plugs different things into them. Of a part that does something its own currents tell.
pub fn places(d: &Design, net: NetId, part: PartId) -> Vec<Vec<usize>> {
    let def = d.def(part);
    let pins: Vec<usize> = (0..def.pins.len()).filter(|i| d.parts[part].pins[*i] == Some(net)).collect();
    if pins.len() < 2 || def.behavior.is_some() || !d.parts[part].elements.is_empty() {
        return vec![pins];
    }
    let hangs = |pin: usize| d.hanging(PinRef { part, pin }).map(|x| x.part).collect::<BTreeSet<_>>();
    // A contact of which nothing is said is one more beside another. A hole of which nothing is said is for another wire.
    let known = pins.iter().map(|pin| hangs(*pin)).find(|x| !x.is_empty()).filter(|_| def.class == PartClass::Connector);
    let mut out: Vec<(BTreeSet<PartId>, Vec<usize>)> = Vec::new();
    for pin in pins {
        let there = Some(hangs(pin)).filter(|x| !x.is_empty()).or(known.clone()).unwrap_or_default();
        match out.iter_mut().find(|x| x.0 == there) {
            Some(x) => x.1.push(pin),
            None => out.push((there, vec![pin])),
        }
    }
    out.into_iter().map(|x| x.1).collect()
}

/// What a part says that it can pass between a net and another one: of all its pins there, or as a
/// whole if a current for good flows through one of them.
fn rated_amps(d: &Design, part: PartId, net: NetId) -> Option<f64> {
    let (def, p) = (d.def(part), &d.parts[part]);
    let pins = || (0..def.pins.len()).filter(|i| p.pins[*i] == Some(net));
    if let Some(amps) = pins().filter_map(|i| def.pins[i].max_amps).reduce(|a, b| a + b) {
        return Some(amps);
    }
    let ends = |e: &Element| e.kind.ways().iter().flat_map(|(a, b)| [e.nodes[*a].clone(), e.nodes[*b].clone()]).collect::<Vec<_>>();
    let passes = |i: usize| match def.pins[i].kind {
        PinKind::PowerIn | PinKind::PowerOut => true,
        PinKind::Passive => p.elements.iter().flat_map(ends).any(|n| n == Node::Pin(i)),
        _ => false,
    };
    let amps = p.params.get("amps").map(|q| q.value).or(def.ratings.amps);
    amps.filter(|_| pins().any(passes))
}

/// What goes through holes in which only resistors beside the board hang, such as the legs of a thermistor, with the most volts that any net has.
fn legs(d: &Design, net: NetId, part: PartId) -> f64 {
    let does_nothing = d.def(part).behavior.is_none() && d.parts[part].elements.is_empty();
    let volts = d.nets.iter().filter_map(|n| n.reaches_volts()).fold(0.0, |a: f64, b| a.max(b.abs()));
    let through = |beside: PinRef| match &d.parts[beside.part].elements[..] {
        [e] if e.kind == ElementKind::Resistor && d.def(beside.part).behavior.is_none() => e.params.get("ohms").map(|ohms| volts / ohms),
        _ => None,
    };
    let pins = (0..d.def(part).pins.len()).filter(|pin| d.parts[part].pins[*pin] == Some(net));
    let at = |pin: usize| {
        let all: Vec<PinRef> = d.hanging(PinRef { part, pin }).collect();
        if all.is_empty() { None } else { all.into_iter().map(through).sum::<Option<f64>>() }
    };
    if does_nothing && volts > 0.0 { pins.map(at).sum::<Option<f64>>().unwrap_or(f64::INFINITY) } else { f64::INFINITY }
}

/// The most that goes from a net through a part: what it takes there while it works (`current`), or what its pins (`max`) or it as a whole are made
/// for, and what the runs have shown if they tell of this net.
pub fn takes(d: &Design, most: &[Most], net: NetId, part: PartId) -> f64 {
    let pins = d.def(part).pins.iter().zip(&d.parts[part].pins).filter(|(_, n)| **n == Some(net));
    let made_for = pins.map(|(pin, _)| pin.draws_amps.or(pin.max_amps).unwrap_or(f64::INFINITY)).sum::<f64>();
    let made_for = rated_amps(d, part, net).map_or(made_for, |amps| amps.min(made_for)).min(legs(d, net, part));
    let shown = || most.iter().find(|m| (m.net, m.part) == (net, part)).map_or(0.0, |m| m.amps);
    if most.iter().any(|m| m.net == net) { made_for.min(shown()) } else { made_for }
}

/// What a track of this width carries for good. A current of a second counts as the smaller one that
/// asks for as much copper.
fn amps(d: &Design, width_mm: f64) -> f64 {
    two_digits(nihilo_physics::lasting_amps(d, width_mm))
}

/// Rounded up, and never to a number that asks for less distance than the volts themselves: 30.0004 V are more than 30 V, and whoever looks at
/// the finished board (P011) takes them as they are.
fn volts_up(exact: f64) -> f64 {
    let up = two_digits(exact);
    let asks = |volts: f64| [Between::Inside, Between::Covered, Between::Bare].map(|at| classes::spacing_mm(volts, at));
    if asks(exact).iter().zip(asks(up)).all(|(exact, up)| *exact <= up) { up } else { two_digits(up * 1.01) }
}

/// Rounded up. Nothing stays nothing.
fn two_digits(exact: f64) -> f64 {
    if exact == 0.0 {
        return 0.0;
    }
    let digit = 10f64.powi_(exact.log10_().floor() as i32 - 1);
    // What a run measures is off by some millionths. Whole numbers over whole numbers print as what
    // they are.
    let steps = (exact / digit - 1e-3).ceil();
    if digit < 1.0 { steps / (1.0 / digit).round() } else { steps * digit }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// The torque of a brake in a harness stands as volts on a net, and kilovolts of it were told of a board with 24 V.
    #[test]
    fn what_no_part_of_the_board_touches_asks_for_no_distance() {
        let mut project = Project::detached();
        project.registry.add_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry").as_ref());
        let source = "use passive, world/bench-supply, connector/screw-terminal\ndevice One { net GND ground\n net A\n net FAR\n j: Screw2\n\
                      j.P1 -- A\n j.P2 -- GND\n A -- r: Res(1k) -- GND\n harness { near: BenchSupply; near.P -- A; near.N -- GND; \
                      far: BenchSupply; far.P -- FAR; far.N -- A }\n board { size 30mm x 30mm; test-points none } }";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let compiled = compile(&project);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let mut nets = vec![nihilo_ir::NetStress::default(); d.nets.len()];
        let [near, far] = ["A", "FAR"].map(|n| d.net_by_name(n).unwrap());
        (nets[near].max_volts, nets[far].min_volts) = (47.3, -1086.0);
        let node = nihilo_ir::NodeReport { nets, ..Default::default() };
        let run = SimReport {
            scenario: "far".into(),
            passed: true,
            fidelity: nihilo_ir::Fidelity::Fine,
            seconds: 1.0,
            host_seconds: 0.0,
            checks: Vec::new(),
            nodes: vec![node],
        };
        assert_eq!(high_volts(&d, &[run]), [(near, 48.0)]);
    }

    /// Holes for the legs of a thermistor on a net of 8 A take 0.4 mA of it, and those for the wire of a cell all.
    #[test]
    fn a_leg_takes_little() {
        let mut p = Project::detached();
        p.registry.add_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry").as_ref());
        let source = "use passive, battery/cells
            part Hole { class test-point\nbrief \"a hole\"\npin 1 A passive\nfootprint \"H\" { pad 1 tht circle 3mm x 3mm at 0mm 0mm drill 1.7mm }
                body 3mm x 3mm x 0.1mm leads 2mm }
            part Ntc { class sensor\noff-board\nbrief \"legs\"\npin 1 A passive\npin 2 B passive\nthrough A B\nmodel { resistor r A B ohms 10kohm }
                source { maker \"X\"; mpn \"Y\"; supplier \"Z\"; price 0.25USD; as-of \"2026-12-27\" }\nbody 4mm x 4mm x 2mm }
            device Leg { net GND ground; net BP 4V amps 8A; net WARM; plus: Hole; plus.A -- BP; minus: Hole; minus.A -- GND
                one: Hole; one.A -- BP; two: Hole; two.A -- WARM; WARM -- r: Res(1k) -- GND
                cell: Inr18650P30b; cell.PLUS -- plus.A; cell.MINUS -- minus.A; ntc: Ntc; ntc.A -- one.A; ntc.B -- two.A
                board { size 30mm x 30mm; test-points none } }";
        p.overlay.insert("hw/main.nhl".into(), source.into());
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{:?}", c.diags));
        let of = |path: &str| takes(&d, &[], d.net_by_name("BP").unwrap(), d.part_by_path(path).unwrap());
        assert!((of("one") - 4e-4).abs() < 1e-9 && of("plus") == f64::INFINITY, "{} {}", of("one"), of("plus"));
    }

    /// 29 V and -9 V: neither is much against ground, and 38 V lie between the two. One of them keeps the distance.
    #[test]
    fn two_nets_far_from_each_other_ask_for_distance() {
        let mut project = Project::detached();
        project.registry.add_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry").as_ref());
        let source = "use passive\ndevice Three { net GND ground\n net A\n net B\n net C\n A -- r: Res(1k) -- B\n C -- s: Res(1k) -- GND\n \
                      board { size 30mm x 30mm; test-points none } }";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let d = compile(&project).design.unwrap();
        let [a, b, c] = ["A", "B", "C"].map(|n| d.net_by_name(n).unwrap());
        let run = |ends: [(f64, f64); 3]| {
            let mut nets = vec![nihilo_ir::NetStress::default(); d.nets.len()];
            [a, b, c].into_iter().zip(ends).for_each(|(n, (low, high))| (nets[n].min_volts, nets[n].max_volts) = (low, high));
            let node = nihilo_ir::NodeReport { nets, ..Default::default() };
            let fidelity = nihilo_ir::Fidelity::Fine;
            SimReport {
                scenario: "x".into(),
                passed: true,
                fidelity,
                seconds: 1.0,
                host_seconds: 0.0,
                checks: Vec::new(),
                nodes: vec![node],
            }
        };
        assert_eq!(high_volts(&d, &[run([(0.0, 29.0), (-8.7, 29.0), (0.0, 5.0)])]), [(b, 38.0)]);
        assert_eq!(high_volts(&d, &[run([(0.0, 29.0), (-0.9, 29.0), (-9.0, 5.0)])]), [(c, 38.0)]);
        assert_eq!(high_volts(&d, &[run([(0.0, 24.0), (-5.0, 24.0), (0.0, 5.0)])]), []);
        // Little more than the limit is more than the limit.
        for volts in [30.0004, 30.02, 30.4, 30.96] {
            assert_eq!(high_volts(&d, &[run([(0.0, volts), (0.0, 24.0), (0.0, 5.0)])]), [(a, 31.0)], "{volts}");
            let between = high_volts(&d, &[run([(0.0, volts - 9.0), (-9.0, 0.0), (0.0, 5.0)])]);
            assert_eq!(between, [(b, 31.0)], "{volts}");
        }
        // Not in one scenario together, so never between them.
        let turns = [run([(0.0, 29.0), (0.0, 1.0), (0.0, 0.0)]), run([(0.0, 1.0), (-9.0, 0.0), (0.0, 0.0)])];
        assert_eq!(high_volts(&d, &turns), []);
    }

    #[test]
    fn a_part_takes_what_it_is_made_for_and_what_was_seen() {
        let mut project = Project::detached();
        let source = "use passive\ndevice Two { net GND ground\n net A\n A -- a: Res(1k) -- GND\n A -- b: Res(1k) -- GND\n\
                      board { size 30mm x 30mm; test-points none } }";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let mut d = compile(&project).design.unwrap();
        let [a, b] = ["a", "b"].map(|p| d.part_by_path(p).unwrap());
        let net = d.net_by_name("A").unwrap();
        assert_eq!(takes(&d, &[], net, a), f64::INFINITY);
        let def = d.parts[a].def;
        d.defs[def].pins.iter_mut().for_each(|p| p.max_amps = Some(3.0));
        assert_eq!(takes(&d, &[], net, a), 3.0);
        // What it takes there while it works is less than what its pin survives.
        d.defs[def].pins.iter_mut().for_each(|p| p.draws_amps = Some(0.5));
        assert_eq!(takes(&d, &[], net, a), 0.5);
        d.defs[def].pins.iter_mut().for_each(|p| p.draws_amps = None);
        // A chip with large pads that says as a whole what it can pass, as a converter does.
        let max: Vec<_> = d.defs[def].pins.iter_mut().map(|p| p.max_amps.take()).collect();
        for p in &mut d.defs[def].footprints.iter_mut().flat_map(|f| &mut f.pads) {
            (p.w, p.h) = (2.0, 2.0);
        }
        d.defs[def].ratings.amps = Some(2.0);
        assert!(contact_mm2(&d, a, net).unwrap() > CONTACT_MM2);
        assert_eq!(takes(&d, &[], net, a), 2.0);
        d.defs[def].ratings.amps = None;
        d.defs[def].pins.iter_mut().zip(max).for_each(|(p, max)| p.max_amps = max);
        // Of what the runs tell of this net, a part that they do not name takes nothing.
        let most = |amps| [Most { net, part: a, amps }];
        assert_eq!([2.0, 5.0].map(|x| takes(&d, &most(x), net, a)), [2.0, 3.0]);
        assert_eq!(takes(&d, &most(2.0), net, b), 0.0);
        assert_eq!(takes(&d, &most(2.0), d.ground, b), 3.0);
    }
}
