//! The constant tables behind `nh_design`, see `rt/circuit_tables.h`.

use super::plan::{
    BRIEF, Guard, Load, MeterKind, PlacedElement, Plan, REACTS, STATES, TieKind, WatchKind, compares, ends_itself, has_cell,
};
use super::solver::{WRITTEN_OUT, body, card_size};
use crate::number::values;
use nihilo_ir::{Element, ElementKind, NetKind, Node, Part, PinDef, PinKind, PinRef, Threshold};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Protection conducts this far below ground and above the supply, V.
const GUARD_VOLTS: f64 = 0.65;
pub(crate) const DRIVE_OHMS: f64 = 40.0;
pub(crate) const PULL_OHMS: f64 = 45e3;
/// Share of the nominal voltage from which on a supply is there.
const STEADY: f64 = 0.9;
/// Lowest resistance of anything, ohms.
const LEAST_OHMS: f64 = 1e-3;

/// The whole generated file.
pub fn source(plan: &Plan) -> String {
    source_with(plan, WRITTEN_OUT)
}

/// `written_out`: see [`WRITTEN_OUT`].
pub fn source_with(plan: &Plan, written_out: usize) -> String {
    let mut out = String::from("/* Tables and solvers of one circuit, made by Nihilo. */\n#include \"circuit_tables.h\"\n\n");
    let _ = writeln!(out, "_Static_assert(NH_STATES == {STATES}, \"circuit.c counts on other tables\");");
    let ldo = card_size(ElementKind::Ldo);
    let _ = writeln!(out, "_Static_assert(sizeof(nh_ldo) == {ldo} * sizeof(double), \"card_size() counts on another nh_ldo\");\n");
    let solvers = solvers(plan, written_out, &mut out);
    let strides = strides(plan, &solvers, &mut out);
    let mut t = Tables { plan, out, first: First::of(plan) };
    t.elements();
    t.pairs();
    t.stacks();
    t.gates();
    t.strains();
    t.meters();
    t.gauges();
    t.beside();
    t.ties();
    t.watches();
    t.pins();
    t.loads();
    t.nets();
    t.parts();
    t.taps();
    t.positions();
    t.clusters(&solvers, &strides);
    t.design();
    t.out
}

/// Writes every solver once and returns the name of the one each cluster uses.
fn solvers(plan: &Plan, written_out: usize, out: &mut String) -> Vec<String> {
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    let mut names = Vec::new();
    for (k, c) in plan.clusters.iter().enumerate() {
        if c.nodes.is_empty() && c.elements.is_empty() {
            names.push("0".into());
            continue;
        }
        let body = body(plan, k, written_out);
        let name = known.entry(body).or_insert_with_key(|body| {
            let nodes: Vec<&str> = c.nodes.iter().map(|n| plan.names[*n].as_str()).collect();
            let _ = writeln!(out, "/* {} */", comment(&nodes.join(", ")));
            let _ = writeln!(out, "static int solve_{k}(const nh_step *s)\n{{");
            let mut depth = 1;
            for line in body.lines() {
                depth -= line.starts_with('}') as usize;
                let _ = writeln!(out, "{}{line}", "    ".repeat(depth));
                depth += line.ends_with('{') as usize;
            }
            out.push_str("}\n\n");
            format!("solve_{k}")
        });
        names.push(name.clone());
    }
    names
}

/// Writes the function that makes a step for each cluster that is solved in steps on its own, once
/// for those that are alike. Returns its names, see `nh_strider`.
fn strides(plan: &Plan, solvers: &[String], out: &mut String) -> Vec<String> {
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    let mut names = Vec::new();
    for (k, c) in plan.clusters.iter().enumerate() {
        // A single net takes steps only if a capacitor loses capacitance with its voltage.
        let stores = plan.elements[c.elements.clone()].iter().any(|e| e.kind == ElementKind::Capacitor);
        if (c.nodes.is_empty() && c.elements.is_empty()) || (c.simple && !stores) {
            names.push("0".into());
            continue;
        }
        let (nodes, coils, rails) = (c.nodes.len(), c.coils.len(), c.rails.len());
        // C has no arrays of nothing.
        let some = nodes.max(1);
        let body = format!(
            "double past[{}], siemens[{some}], amps[{some}];\n    return nh_go_on(r, {}, past, siemens, amps, {nodes}, {coils}, {rails});",
            nodes + coils + rails,
            solvers[k]
        );
        let write = |body: &String| {
            let _ = writeln!(out, "static double stride_{k}(nh_stride *r)\n{{\n    {body}\n}}\n");
            format!("stride_{k}")
        };
        names.push(known.entry(body).or_insert_with_key(write).clone());
    }
    names
}

/// First number of each cluster among cards, capacitors.
struct First {
    card: Vec<usize>,
    store: Vec<usize>,
    regulators: usize,
    legs: usize,
    motors: usize,
    batteries: usize,
}

fn is_motor(kind: ElementKind) -> bool {
    matches!(kind, ElementKind::Pmsm | ElementKind::Dcmotor)
}

impl First {
    fn of(plan: &Plan) -> First {
        let mut f = First { card: vec![0], store: vec![0], regulators: 0, legs: 0, motors: 0, batteries: 0 };
        for c in &plan.clusters {
            let elements = &plan.elements[c.elements.clone()];
            f.card.push(f.card[f.card.len() - 1] + elements.iter().map(|e| card_size(e.kind)).sum::<usize>());
            f.store.push(f.store[f.store.len() - 1] + elements.iter().filter(|e| e.kind == ElementKind::Capacitor).count());
            f.regulators += elements.iter().filter(|e| e.kind == ElementKind::Ldo).count();
            f.legs += elements.iter().filter(|e| e.kind == ElementKind::Bridge).count();
            f.batteries += elements.iter().filter(|e| e.kind == ElementKind::Battery).count();
            f.motors += elements.iter().filter(|e| is_motor(e.kind)).count();
        }
        f
    }
}

struct Tables<'p, 'd> {
    plan: &'p Plan<'d>,
    out: String,
    first: First,
}

impl Tables<'_, '_> {
    /// An array of rows. C has no empty ones.
    fn table(&mut self, kind: &str, name: &str, rows: &[String]) {
        let _ = writeln!(self.out, "static const {kind} {name}[] = {{");
        if rows.is_empty() {
            self.out += "    {0},\n";
        }
        for r in rows {
            let _ = writeln!(self.out, "    {r},");
        }
        self.out += "};\n";
    }
    fn numbers(&mut self, name: &str, numbers: &[i64]) {
        let _ = write!(self.out, "static const int {name}[] = {{");
        for (i, n) in numbers.iter().enumerate() {
            let _ = write!(self.out, "{}{n},", if i % 20 == 0 { "\n    " } else { " " });
        }
        if numbers.is_empty() {
            self.out += "0";
        }
        self.out += "\n};\n";
    }

    fn elements(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        let (mut card, mut store, mut regulator, mut leg, mut motor, mut battery) = (0, 0, 0, 0, 0, 0);
        let positions = 1 + p.clusters.iter().map(|c| c.nodes.len() + c.coils.len() + c.rails.len()).sum::<usize>();
        let mut to_ground = vec![Vec::new(); positions];
        for (i, e) in p.elements.iter().enumerate() {
            let part = &p.design.parts[e.part];
            let before = values(&part.elements[..e.index.min(part.elements.len())]).count();
            // A bridge that stands for two transistors has none.
            let param = if e.pair.is_some() { p.numbers.param_count() } else { p.numbers.first_param(e.part) + before };
            let (mut at, mut slot, mut coil) = ([0; 6], -1, -1);
            let mut meters = [-1; 3];
            if let Some(k) = e.cluster {
                for (a, n) in at.iter_mut().zip(&e.nodes) {
                    // Another cluster may watch the enable of a regulator.
                    let seen = p.home(*n).is_none_or(|(home, _)| home == k || p.clusters[k].rails.contains(n));
                    *a = if seen { p.position(k, *n) } else { 0 };
                }
                if e.kind == ElementKind::Capacitor && at[..2].contains(&0) {
                    to_ground[at[0] + at[1]].push(i as i64);
                }
                slot = match e.kind {
                    ElementKind::Capacitor => store,
                    ElementKind::Ldo => regulator,
                    ElementKind::Bridge => leg,
                    ElementKind::Battery => battery,
                    kind if is_motor(kind) => motor,
                    _ => -1,
                };
                let c = &p.clusters[k];
                coil = number(c.coils.iter().position(|x| *x == i).map(|n| c.at + c.nodes.len() + n));
                let measured = |kind| if e.measured { p.meter(k, kind) } else { None };
                let enters = (0..e.nodes.len()).any(|t| p.is_supply_terminal(e, t));
                let amps = if enters {
                    p.meter(k, MeterKind::Amps(e.part))
                } else {
                    e.counted.and_then(|_| p.meter(k, MeterKind::Through(e.part))).or_else(|| p.meter(k, MeterKind::Beside(i)))
                };
                let volts = measured(MeterKind::Volts(e.part)).or_else(|| p.meter(k, MeterKind::VoltsBeside(i)));
                meters = [number(amps), number(volts), number(p.meter(k, MeterKind::Heat(e.part)))];
            }
            let is_of = |x: &PlacedElement, bridge: usize| x.stands.is_some_and(|s| s.bridge == bridge);
            let (stands, like, mate) = match e.stands {
                Some(s) => {
                    let next = (i + 1..p.elements.len()).find(|n| is_of(&p.elements[*n], s.bridge));
                    (Some(s.bridge), Some(s.diode), next)
                }
                None => (
                    p.elements.iter().position(|x| is_of(x, i)),
                    p.elements.iter().position(|x| x.stands.is_some_and(|s| s.diode == i)),
                    e.mate,
                ),
            };
            rows.push(format!(
                "{{NH_{}, {}, {}, {param}, {card}, {}, {{{}}}, {slot}, {coil}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}}}",
                e.kind.name().to_uppercase(),
                e.harness,
                e.part,
                number(e.cluster),
                join(&at),
                number(e.choke),
                e.choke_end,
                e.arms,
                number(e.behind),
                number(mate),
                number(e.pair.or_else(|| p.pairs.iter().position(|x| x.fets.contains(&i)))),
                number(stands),
                number(like),
                join(&meters),
                e.counted == Some(true),
                e.limited
            ));
            card += card_size(e.kind);
            store += (e.kind == ElementKind::Capacitor) as i64;
            regulator += (e.kind == ElementKind::Ldo) as i64;
            leg += (e.kind == ElementKind::Bridge) as i64;
            battery += (e.kind == ElementKind::Battery) as i64;
            motor += is_motor(e.kind) as i64;
        }
        self.table("nh_element_def", "elements", &rows);
        let mut first = vec![0];
        first.extend(to_ground.iter().scan(0, |n, x| {
            *n += x.len() as i64;
            Some(*n)
        }));
        self.numbers("first_to_ground", &first);
        self.numbers("to_ground", &to_ground.concat());
        let mut owner = vec![0; p.numbers.param_count()];
        for (i, e) in p.elements.iter().enumerate().filter(|(_, e)| e.pair.is_none() && e.stands.is_none()) {
            let elements = &p.design.parts[e.part].elements;
            let first = p.numbers.first_param(e.part) + values(&elements[..e.index]).count();
            for owner in &mut owner[first..first + e.kind.params().len()] {
                *owner = i as i64;
            }
        }
        self.numbers("param_element", &owner);
        let stores = (0..p.elements.len()).filter(|i| p.elements[*i].kind == ElementKind::Capacitor && p.elements[*i].cluster.is_some());
        self.numbers("stores", &stores.map(|i| i as i64).collect::<Vec<_>>());
    }

    fn pairs(&mut self) {
        let p = self.plan;
        let pin = |r| p.pins.iter().position(|q| q.r == r);
        // Only a current that counts is that of its part, or of an element beside the first.
        let idle = |fet: usize| {
            let e = &p.elements[fet];
            e.counted.map(|_| ()).or(e.beside.map(|_| ())).and_then(|_| p.meter(e.cluster.expect("a pair is solved"), MeterKind::Idle(fet)))
        };
        let rows = p.pairs.iter().map(|x| {
            format!(
                "{{{}, {{{}}}, {{{}}}, {{{}}}, {}, {{{}}}, {{{}}}, {{{}}}, {{{}}}, {}}}",
                x.bridge,
                join(&x.fets),
                join(&x.pins.map(|r| number(pin(r)))),
                join(&x.resistors.map(number)),
                number(x.shunt),
                join(&x.contacts.map(number)),
                join(&x.series.map(number)),
                join(&x.fets.map(|fet| number(idle(fet)))),
                join(&x.fets.map(|fet| number(gauge(p, MeterKind::Steep(fet))))),
                number(p.elements.iter().position(|e| e.boots == Some(x.bridge)))
            )
        });
        let rows: Vec<String> = rows.collect();
        self.table("nh_pair_def", "pairs", &rows);
    }

    fn beside(&mut self) {
        let p = self.plan;
        let volts = |i: usize| p.meters.iter().position(|m| m.kind == MeterKind::VoltsBeside(i));
        let others = p.elements.iter().enumerate().filter(|(_, e)| e.beside.is_some());
        let rows: Vec<String> =
            others.map(|(i, e)| format!("{{{}, {}, {}}}", e.part, number(gauge(p, MeterKind::Steep(i))), number(volts(i)))).collect();
        self.table("nh_beside_def", "besides", &rows);
    }

    fn stacks(&mut self) {
        let rows: Vec<String> = self.plan.stacks.iter().map(|s| format!("{{{{{}}}}}", join(s))).collect();
        self.table("nh_stack_def", "stacks", &rows);
    }

    fn strains(&mut self) {
        let p = self.plan;
        let rows: Vec<String> = p.strains.iter().map(|e| format!("{{{e}, {}}}", p.elements[*e].index)).collect();
        self.table("nh_strain_def", "strains", &rows);
    }

    fn gates(&mut self) {
        let p = self.plan;
        let (mut rows, mut items) = (Vec::new(), Vec::new());
        for g in &p.gates {
            let k = p.elements[g.element].cluster.expect("the gate of a cluster");
            rows.push(format!("{{{}, {}, {}, {}, {}}}", g.element, items.len(), g.links.len(), g.pins.len(), g.anchors.len()));
            items.extend(g.links.iter().chain(&g.pins).map(|i| *i as i64));
            items.extend(g.anchors.iter().map(|n| p.position(k, *n) as i64));
        }
        self.table("nh_gate_def", "gates", &rows);
        self.numbers("gate_items", &items);
    }

    fn meters(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        for m in &p.meters {
            let (kind, part) = match m.kind {
                MeterKind::Through(part) => ("THROUGH", part),
                MeterKind::Beside(element) => ("THROUGH", p.elements[element].part),
                MeterKind::Amps(part) => ("AMPS", part),
                MeterKind::Heat(part) => ("HEAT", part),
                MeterKind::Idle(element) => ("IDLE", p.elements[element].part),
                MeterKind::Steep(element) => ("STEEP", p.elements[element].part),
                MeterKind::Stage(pin) => ("STAGE", p.pins[pin].r.part),
                MeterKind::Source => ("SOURCE", 0),
                MeterKind::Power => ("POWER", 0),
                MeterKind::Volts(part) => ("VOLTS", part),
                MeterKind::VoltsBeside(element) => ("VOLTS", p.elements[element].part),
                MeterKind::Gate(element) => ("GATE", p.elements[element].part),
                MeterKind::Draw(_) => ("DRAW", 0),
            };
            let shared = self.is_shared(m.kind);
            let gauge = number(gauge(p, m.kind));
            rows.push(format!("{{NH_{kind}, {shared}, {part}, {gauge}, {}}}", number(m.cluster)));
        }
        self.table("nh_meter_def", "meters", &rows);
    }

    /// Its gauge shows the sum of several. Any net may get a source, so that of the
    /// supply always does.
    fn is_shared(&self, kind: MeterKind) -> bool {
        let p = self.plan;
        let of = |kind| gauge(p, kind);
        kind == MeterKind::Source || of(kind).is_some() && p.meters.iter().filter(|m| of(m.kind) == of(kind)).count() > 1
    }

    fn gauges(&mut self) {
        let p = self.plan;
        let (mut rows, mut list) = (Vec::new(), Vec::new());
        for g in 0..gauge_count(p) {
            let first = list.len();
            list.extend((0..p.meters.len()).filter(|m| gauge(p, p.meters[*m].kind) == Some(g)).map(|m| m as i64));
            rows.push(format!("{{{first}, {}}}", list.len() - first));
        }
        self.table("nh_gauge_def", "gauges", &rows);
        self.numbers("gauge_meters", &list);
    }

    fn ties(&mut self) {
        let p = self.plan;
        let rows: Vec<String> = p
            .ties
            .iter()
            .map(|t| format!("{{{}, {}, {}}}", number(t.pin), p.position(t.cluster, t.from), p.position(t.cluster, t.to)))
            .collect();
        self.table("nh_tie_def", "ties", &rows);
    }

    fn watches(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        for w in &p.watches {
            let fixed = |volts| Threshold { ratio: 0.0, offset: volts };
            let (kind, index, up, down) = match w.kind {
                WatchKind::Cell(pin) => {
                    let [up, down] = levels(p.pin_def(p.pins[pin].r));
                    ("CELL", pin, up, down)
                }
                WatchKind::Powered(part) => {
                    let b = p.design.def(part).behavior.as_ref().unwrap();
                    ("POWERED", part, fixed(b.supply_on), fixed(b.supply_off))
                }
                // The levels are parameters.
                WatchKind::Enable(e) => ("ENABLE", e, fixed(0.0), fixed(0.0)),
            };
            let place = |n| w.cluster.map_or(0, |k| p.position(k, n));
            let nominal = p.design.nets.get(w.supply).and_then(|n| n.volts).filter(|_| w.supply != w.ground);
            rows.push(format!(
                "{{NH_{kind}, {index}, {}, {}, {}, {}, {:?}, {:?}, {:?}, {:?}, {:?}}}",
                number(w.cluster),
                place(w.at),
                place(w.ground),
                place(w.supply),
                up.ratio,
                up.offset,
                down.ratio,
                down.offset,
                nominal.map_or(0.0, |volts| STEADY * volts)
            ));
        }
        self.table("nh_watch_def", "watches", &rows);
    }

    fn watch(&self, kind: WatchKind) -> i64 {
        number(self.plan.watches.iter().position(|w| w.kind == kind))
    }

    fn pins(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        for (i, x) in p.pins.iter().enumerate() {
            let q = p.pin_def(x.r);
            let part = &p.design.parts[x.r.part];
            let virt = !p.design.def(x.r.part).on_board();
            let home = p.home(x.net).map(|(k, _)| k);
            let cell = has_cell(q) && home.is_some();
            let place = |n: usize| if let (true, Some(k)) = (cell, home) { p.position(k, n) } else { 0 };
            // A virtual part without a supply pin drives from an ideal source.
            let ideal = if x.high.is_none() { part.params.get("volts").map_or(3.3, |v| v.value) } else { 0.0 };
            let meter = |kind| if cell { number(p.meter(home.unwrap(), kind)) } else { -1 };
            let tie = |kind| number(p.ties.iter().position(|t| t.pin == Some(i) && t.kind == kind));
            let place_in_list = home.filter(|_| cell).map(|k| {
                let before: usize = p.clusters[..k].iter().map(|c| c.pins.len()).sum();
                before + p.clusters[k].pins.iter().position(|other| *other == i).unwrap()
            });
            let ceiling = match x.guard {
                Guard::Supply => GUARD_VOLTS,
                Guard::Fixed(v) => v,
                _ => 0.0,
            };
            let siemens = |ohms: Option<f64>, usual: f64| 1.0 / ohms.unwrap_or(usual).max(LEAST_OHMS);
            rows.push(format!(
                "{{{}, {}, {}, {}, {}, {}, {}, {}, {ideal:?}, {:?}, {:?}, {:?}, {:?}, {ceiling:?}, {}, {}, {}, {virt}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}}}",
                quoted(&p.design.pin_path(x.r)),
                x.r.part,
                x.net,
                number(home),
                number(place_in_list),
                p.home(x.net).map_or(0, |(k, _)| p.position(k, x.net)),
                x.high.map_or(0, place),
                place(x.low),
                if p.drives(i) { siemens(q.drive_ohms, DRIVE_OHMS) } else { 0.0 },
                if q.kind.is_digital() { siemens(q.pull_ohms, PULL_OHMS) } else { 0.0 },
                if q.kind.is_digital() && !controls(&p.design.parts[x.r.part], x.r.pin) { q.leakage_amps.unwrap_or(0.0) / x.volts } else { 0.0 },
                x.farads,
                x.guard != Guard::None,
                x.guard == Guard::Supply,
                matches!(x.guard, Guard::Fixed(_)),
                q.kind.is_digital(),
                q.kind == PinKind::OpenDrain,
                x.high.is_some() && cell,
                x.lenient,
                x.measured,
                tie(TieKind::High),
                tie(TieKind::Low),
                meter(MeterKind::Heat(x.r.part)),
                meter(MeterKind::Stage(i)),
                if x.enters { meter(MeterKind::Amps(x.r.part)) } else { -1 },
                x.high.map_or(-1, |n| meter(MeterKind::Draw(n))),
                meter(MeterKind::Draw(x.low)),
                self.watch(WatchKind::Cell(i)),
                number(p.loads.iter().position(|l| l.pin == i)),
            ));
        }
        self.table("nh_pin_def", "pins", &rows);
    }

    fn loads(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        for l in &p.loads {
            let tie = p.ties.iter().position(|t| t.pin == Some(l.pin) && t.kind == TieKind::Load);
            let tap = if p.draws_from_supply(l) { p.taps.iter().position(|t| *t == l.from) } else { None };
            rows.push(format!("{{{}, {}, {}, {}, {}, {}}}", l.pin, l.part, number(tap), number(tie), number(l.amps), number(l.heat)));
        }
        self.table("nh_load_def", "loads", &rows);
    }

    fn nets(&mut self) {
        let p = self.plan;
        let mut on: Vec<Vec<usize>> = vec![Vec::new(); p.numbers.net_count()];
        // In the order of the design, which decides between inputs that are alike.
        let listed = p.design.nets.iter().flat_map(|n| n.pins.iter().map(|r| p.numbers.pin(*r)));
        let loose = (0..p.pins.len()).filter(|i| p.pins[*i].net >= p.design.nets.len());
        for i in listed.chain(loose) {
            on[p.pins[i].net].push(i);
        }
        let mut rows = Vec::new();
        for (n, pins) in on.iter().enumerate() {
            // An instrument of the bench without a supply knows nothing of the levels here, nor when they count,
            // a comparator has levels of its own, and what only pulls down has none.
            let deaf = |r: PinRef| !p.design.def(r.part).listens(r.pin);
            let pin = |i: usize| p.pin_def(p.pins[i].r);
            let doubt = |i: usize| (deaf(p.pins[i].r), compares(pin(i)), p.pins[i].high.is_none());
            let first = pins.iter().copied().filter(|i| pin(*i).kind.has_input()).min_by_key(|i| doubt(*i));
            // One whose levels lie between those of the first, at the same supply, hears all that the first one hears, and may
            // believe a level that the first does not. Others may be at a voltage that the net never comes to.
            let between = |i: usize, first: usize| {
                let ([up, down], [highest, lowest]) = (at_nominal(p, i), at_nominal(p, first));
                p.pins[i].high == p.pins[first].high && doubt(i) == doubt(first) && up <= highest && down >= lowest
            };
            let inside = |a: usize, b: &usize| if pin(*b).kind.has_input() && between(*b, a) { *b } else { a };
            let cell = first.map(|first| pins.iter().fold(first, inside));
            let nominal = p.design.nets.get(n).filter(|n| n.kind == NetKind::Power).and_then(|n| n.volts).unwrap_or(0.0);
            let hold = if pins.iter().any(|i| ends_itself(p.design, p.pins[*i].r)) { REACTS } else { BRIEF };
            rows.push(format!(
                "{{{}, {}, {}, {nominal:?}, {}, {:?}, {hold:?}}}",
                quoted(&p.names[n]),
                p.home(n).map_or(0, |(k, _)| p.position(k, n)),
                number(p.home(n).map(|(k, _)| k)),
                cell.map_or(-1, |i| self.watch(WatchKind::Cell(i))),
                first.map_or(0.0, |i| p.pins[i].volts),
            ));
        }
        self.table("nh_net_def", "nets", &rows);
    }

    fn parts(&mut self) {
        let p = self.plan;
        let mut rows = Vec::new();
        for (i, part) in p.design.parts.iter().enumerate() {
            rows.push(format!(
                "{{{}, {}, {}, {}, {}, {}, {}}}",
                quoted(&part.path),
                p.numbers.first_pin(i),
                part.pins.len(),
                self.watch(WatchKind::Powered(i)),
                p.numbers.first_param(i),
                values(&part.elements).count(),
                number(p.meters.iter().position(|m| m.kind == MeterKind::Volts(i)))
            ));
        }
        self.table("nh_part_def", "parts", &rows);
    }

    fn taps(&mut self) {
        let p = self.plan;
        let (mut rows, mut copies, mut stores, mut loads) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut sag = 0;
        for t in &p.taps {
            let k = p.home(*t).expect("a tap is no ground").0;
            let (first, first_store, first_load) = (copies.len(), stores.len(), loads.len());
            copies.extend((0..p.clusters.len()).filter(|k| p.clusters[*k].rails.contains(t)).map(|k| p.position(k, *t) as i64));
            // One that leads to a signal holds nothing: that net goes along.
            let on = |e: &super::plan::PlacedElement| e.kind == ElementKind::Capacitor && e.cluster == Some(k) && e.nodes.contains(t);
            stores.extend((0..p.elements.len()).filter(|i| on(&p.elements[*i])).map(|i| i as i64));
            let here = |l: &Load| p.draws_from_supply(l) && l.from == *t;
            loads.extend((0..p.loads.len()).filter(|i| here(&p.loads[*i])).map(|i| i as i64));
            rows.push(format!(
                "{{{}, {k}, {first}, {}, {first_store}, {}, {first_load}, {}, {sag}}}",
                p.position(k, *t),
                copies.len() - first,
                stores.len() - first_store,
                loads.len() - first_load
            ));
            sag += p.clusters[k].nodes.len();
        }
        self.table("nh_tap_def", "taps", &rows);
        self.numbers("tap_copies", &copies);
        self.numbers("tap_stores", &stores);
        self.numbers("tap_loads", &loads);
    }

    /// What lies at each position.
    fn positions(&mut self) {
        let p = self.plan;
        let (mut nets, mut clusters, mut taps, mut coils, mut rings) = (vec![-1], vec![-1], vec![-1], vec![-1], vec![0]);
        let mut names = vec![p.names[p.ground].clone()];
        let ringing = p.ringing();
        for (k, c) in p.clusters.iter().enumerate() {
            for n in &c.nodes {
                nets.push(if *n < p.numbers.net_count() { *n as i64 } else { -1 });
                taps.push(-1);
                names.push(p.names[*n].clone());
            }
            for e in &c.coils {
                nets.push(-1);
                taps.push(-1);
                let e = &p.elements[*e];
                names.push(format!("{}.{}", p.design.parts[e.part].path, p.definition(e).name));
            }
            for r in &c.rails {
                nets.push(-1);
                taps.push(number(p.taps.iter().position(|t| t == r)));
                names.push(p.names[*r].clone());
            }
            rings.extend(c.nodes.iter().map(|n| ringing.contains(n) as i64));
            coils.resize(coils.len() + c.nodes.len(), -1);
            coils.extend(c.coils.iter().map(|e| *e as i64));
            coils.resize(coils.len() + c.rails.len(), -1);
            rings.resize(coils.len(), 0);
            clusters.resize(names.len(), k as i64);
        }
        self.numbers("net_of", &nets);
        self.numbers("cluster_of", &clusters);
        self.numbers("tap_of", &taps);
        self.numbers("coil_at", &coils);
        self.numbers("rings", &rings);
        let rows: Vec<String> = names.iter().map(|n| quoted(n)).collect();
        self.table("char *const", "nodes", &rows);
    }

    fn clusters(&mut self, solvers: &[String], strides: &[String]) {
        let p = self.plan;
        let (mut rows, mut pins, mut shared) = (Vec::new(), Vec::new(), Vec::new());
        let (mut modal, mut terms, mut members) = (0, 0, 0);
        let of = |t: &usize| p.home(*t).map(|(k, _)| k);
        for (k, c) in p.clusters.iter().enumerate() {
            let (first, first_shared) = (pins.len(), shared.len());
            pins.extend(c.pins.iter().map(|i| *i as i64));
            shared.extend(c.meters.clone().filter(|m| self.is_shared(p.meters[*m].kind)).map(|m| m as i64));
            let stacks = super::plan::range_of(&p.stacks, |s| p.elements[s[0]].cluster == Some(k));
            let gates = super::plan::range_of(&p.gates, |g| p.elements[g.element].cluster == Some(k));
            let strains = super::plan::range_of(&p.strains, |e| p.elements[*e].cluster == Some(k));
            let count = |fits: fn(MeterKind) -> bool| p.meters[c.meters.clone()].iter().filter(|m| fits(m.kind)).count();
            rows.push(format!(
                "{{{}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {first_shared}, {}, {}, {}, {}, {}, {first}, {}, {}, {}, {}, {modal}, {terms}, {}, {}, {}, {members}, {:?}, {}, {}, {}, {}, {}, {}}}",
                solvers[k],
                strides[k],
                c.at,
                c.nodes.len(),
                c.coils.len(),
                c.rails.len(),
                self.first.card[k],
                c.elements.start,
                c.elements.len(),
                self.first.store[k],
                self.first.store[k + 1] - self.first.store[k],
                c.meters.start,
                c.meters.len(),
                count(|kind| matches!(kind, MeterKind::Through(_) | MeterKind::Beside(_))),
                count(MeterKind::is_current),
                count(MeterKind::is_gentle),
                count(MeterKind::is_summed),
                shared.len() - first_shared,
                c.ties.start,
                c.ties.len(),
                c.watches.start,
                c.watches.len(),
                c.pins.len(),
                c.pins.iter().filter(|i| p.pins[**i].guard != Guard::None).count(),
                c.simple,
                c.states,
                number(p.home_of(k)),
                p.taps.iter().position(|t| of(t) == Some(k)).unwrap_or(0),
                p.taps.iter().filter(|t| of(t) == Some(k)).count(),
                c.still,
                stacks.start,
                stacks.len(),
                gates.start,
                gates.len(),
                strains.start,
                strains.len()
            ));
            members += (p.supplies..p.clusters.len()).filter(|other| k < p.supplies && p.home_of(*other) == Some(k)).count();
            modal += (c.states > 0) as usize;
            terms += c.terms();
        }
        self.table("nh_cluster_def", "clusters", &rows);
        self.numbers("cluster_pins", &pins);
        self.numbers("shared_meters", &shared);
    }

    fn design(&mut self) {
        let p = self.plan;
        let positions = 1 + p.clusters.iter().map(|c| c.positions()).sum::<usize>();
        let cards: usize = p.elements.iter().map(|e| card_size(e.kind)).sum();
        let counts = [
            ("positions", positions),
            ("clusters", p.clusters.len()),
            ("supplies", p.supplies),
            ("elements", p.elements.len()),
            ("cards", cards),
            ("stores", self.first.store[p.clusters.len()]),
            ("meters", p.meters.len()),
            ("gauges", gauge_count(p)),
            ("ties", p.ties.len()),
            ("watches", p.watches.len()),
            ("pins", p.pins.len()),
            ("loads", p.loads.len()),
            ("nets", p.numbers.net_count()),
            ("parts", p.design.parts.len()),
            ("taps", p.taps.len()),
            ("params", p.numbers.param_count()),
            ("regulators", self.first.regulators),
            ("legs", self.first.legs),
            ("pairs", p.pairs.len()),
            ("besides", p.others()),
            ("stacks", p.stacks.len()),
            ("gates", p.gates.len()),
            ("strains", p.strains.len()),
            ("motors", self.first.motors),
            ("batteries", self.first.batteries),
            ("modals", p.clusters.iter().filter(|c| c.states > 0).count()),
            ("terms", p.clusters.iter().map(|c| c.terms()).sum()),
        ];
        let tables = [
            ("cluster", "clusters"),
            ("element", "elements"),
            ("pair", "pairs"),
            ("beside", "besides"),
            ("stack", "stacks"),
            ("gate", "gates"),
            ("strain", "strains"),
            ("gate_items", "gate_items"),
            ("meter", "meters"),
            ("gauge", "gauges"),
            ("tie", "ties"),
            ("watch", "watches"),
            ("pin", "pins"),
            ("load", "loads"),
            ("net", "nets"),
            ("part", "parts"),
            ("tap", "taps"),
            ("gauge_meters", "gauge_meters"),
            ("cluster_pins", "cluster_pins"),
            ("shared_meters", "shared_meters"),
            ("tap_copies", "tap_copies"),
            ("tap_stores", "tap_stores"),
            ("tap_loads", "tap_loads"),
            ("first_to_ground", "first_to_ground"),
            ("to_ground", "to_ground"),
            ("param_element", "param_element"),
            ("store", "stores"),
            ("net_of", "net_of"),
            ("cluster_of", "cluster_of"),
            ("tap_of", "tap_of"),
            ("coil_at", "coil_at"),
            ("rings", "rings"),
            ("node", "nodes"),
        ];
        self.out += "\nconst nh_circuit_def nh_design = {\n";
        for (field, n) in counts {
            let _ = writeln!(self.out, "    .{field} = {n},");
        }
        for (field, table) in tables {
            let _ = writeln!(self.out, "    .{field} = {table},");
        }
        self.out += "};\n";
    }
}

/// Number of the quantity whose peak a meter is part of.
fn gauge(plan: &Plan, kind: MeterKind) -> Option<usize> {
    let parts = plan.design.parts.len();
    match kind {
        MeterKind::Steep(element) | MeterKind::Beside(element) => {
            let e = &plan.elements[element];
            // What stands for a diode shows what that carries.
            let e = e.stands.map_or(e, |s| &plan.elements[s.diode]);
            let own = |n: usize| 2 * parts + 1 + plan.pins.len() + n;
            e.counted.map(|_| 2 * e.part).or_else(|| e.beside.map(own))
        }
        MeterKind::Through(part) | MeterKind::Amps(part) => Some(2 * part),
        MeterKind::Heat(part) => Some(2 * part + 1),
        MeterKind::Source => Some(2 * parts),
        MeterKind::Stage(pin) => Some(2 * parts + 1 + pin),
        _ => None,
    }
}
fn gauge_count(plan: &Plan) -> usize {
    2 * plan.design.parts.len() + 1 + plan.pins.len() + plan.others()
}

/// An index, -1 for none.
fn number(i: Option<usize>) -> i64 {
    i.map_or(-1, |i| i as i64)
}
fn join<T: ToString>(numbers: &[T]) -> String {
    numbers.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
}
/// A string of C.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for b in s.bytes() {
        match b {
            b'"' | b'\\' => out.extend(['\\', b as char]),
            b' '..=b'~' => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out + "\""
}
/// Text that cannot end a comment.
fn comment(s: &str) -> String {
    s.replace("*/", "* /")
}

/// Whether a pin is nothing but the gate of a transistor. What the datasheet of one says of its
/// leakage is the most that leaves the factory, some hundred times what is usual, and with it a gate
/// whose driver is gone would look as if it emptied itself within a blink. It keeps its charge.
fn controls(part: &Part, pin: usize) -> bool {
    let at = |e: &Element, n: usize| e.nodes.get(n) == Some(&Node::Pin(pin));
    let mut gates = part.elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos));
    gates.any(|e| at(e, 1) && !at(e, 0) && !at(e, 2))
}

/// The same at the nominal voltage of its supply, V.
fn at_nominal(p: &Plan, pin: usize) -> [f64; 2] {
    levels(p.pin_def(p.pins[pin].r)).map(|l| l.at(p.pins[pin].volts))
}

/// Where an input switches, up and down.
fn levels(q: &PinDef) -> [Threshold; 2] {
    [q.vih.unwrap_or(Threshold { ratio: 0.7, offset: 0.0 }), q.vil.unwrap_or(Threshold { ratio: 0.3, offset: 0.0 })]
}
