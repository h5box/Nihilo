//! C code that solves one cluster for one implicit step. The matrix is written
//! out element by element in the order of elimination, so nothing is looked up
//! and nothing that is zero is computed.

use super::plan::{Cluster, MeterKind, NodeId, PlacedElement, Plan, STILL, TieKind, WatchKind, currents};
use nihilo_ir::ElementKind;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

/// Constants of an element in `nh_step.card`.
pub fn card_size(kind: ElementKind) -> usize {
    use ElementKind::*;
    match kind {
        Resistor => 1,
        Inductor | Supply | Load => 2,
        Capacitor | Switch => 4,
        Diode => 10,
        Ldo => 11,
        Nmos | Pmos => 12,
        // As much as the two transistors need that one may stand for.
        Bridge => 31,
        Dcmotor => 3,
        Pmsm => 5,
        Opamp | Sense | Battery => 12,
        Npn | Pnp => 7,
    }
}

/// So many supplies of a cluster have what they draw written out number by number, and so many nodes that all meet each other their
/// elimination, which is faster while they are few. Lists and loops do the rest, with the same steps in the same order.
pub const WRITTEN_OUT: usize = 8;

/// Where a voltage comes from.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Ground,
    /// Unknown, by its place in the order of elimination.
    Free(usize),
    /// Entry of `y` that is given.
    Fixed(usize),
}

/// Sum of terms, each a product with its sign.
#[derive(Clone, Default)]
struct Sum(String);

impl Sum {
    fn add(&mut self, plus: bool, term: &str) {
        let sign = match (plus, self.0.is_empty()) {
            (true, true) => "",
            (true, false) => " + ",
            (false, true) => "-",
            (false, false) => " - ",
        };
        let _ = write!(self.0, "{sign}{term}");
    }
    fn text(&self) -> &str {
        if self.0.is_empty() { "0" } else { &self.0 }
    }
}

/// Coefficients and right-hand sides collected from the elements.
#[derive(Default)]
struct System {
    matrix: BTreeMap<(usize, usize), Sum>,
    right: BTreeMap<usize, Sum>,
    /// What a volt at a given entry of `y` pushes into a node.
    pushes: BTreeMap<(usize, usize), Sum>,
    /// What a volt at a node, or at the entry itself, draws from a given entry.
    draws: BTreeMap<(usize, Option<usize>), Sum>,
    /// What a volt at another given entry draws from it without any node between.
    direct: BTreeMap<(usize, usize), Sum>,
}

impl System {
    /// A current of `g` times the voltage at `of`, leaving node `row`.
    fn depends(&mut self, row: End, of: End, plus: bool, g: &str) {
        match (row, of) {
            (End::Free(row), End::Free(col)) => self.matrix.entry((row, col)).or_default().add(plus, g),
            (End::Free(row), End::Fixed(at)) => {
                self.right.entry(row).or_default().add(!plus, &format!("{g} * {}", volts(of)));
                self.pushes.entry((row, at)).or_default().add(!plus, g);
            }
            (End::Fixed(at), End::Free(col)) => self.draws.entry((at, Some(col))).or_default().add(plus, g),
            (End::Fixed(at), End::Fixed(other)) if at == other => self.draws.entry((at, None)).or_default().add(plus, g),
            (End::Fixed(at), End::Fixed(other)) => self.direct.entry((at, other)).or_default().add(plus, g),
            (End::Ground, _) | (_, End::Ground) => {}
        }
    }
    /// A constant current leaving node `row`.
    fn constant(&mut self, row: End, plus: bool, k: &str) {
        if let End::Free(row) = row {
            self.right.entry(row).or_default().add(!plus, k);
        }
    }
    /// `i = g (a - b) + k` from a to b.
    fn line(&mut self, a: End, b: End, g: &str, k: Option<&str>) {
        for (row, leaves) in [(a, true), (b, false)] {
            self.depends(row, a, leaves, g);
            self.depends(row, b, !leaves, g);
            if let Some(k) = k {
                self.constant(row, leaves, k);
            }
        }
    }
    /// `i = g1 (a - c) + g2 (b - c) + k` from `from` to `to`.
    fn plane(&mut self, from: End, to: End, (a, b, c): (End, End, End), name: &str) {
        let (g1, g2, k) = (format!("{name}.g1"), format!("{name}.g2"), format!("{name}.k"));
        for (row, leaves) in [(from, true), (to, false)] {
            self.depends(row, a, leaves, &g1);
            self.depends(row, b, leaves, &g2);
            self.depends(row, c, !leaves, &format!("({g1} + {g2})"));
            self.constant(row, leaves, &k);
        }
    }
}

fn volts(e: End) -> String {
    match e {
        End::Ground => "0".into(),
        End::Free(i) => format!("v{i}"),
        End::Fixed(i) => format!("u{i}"),
    }
}
/// Voltage from `a` to `b`.
fn across(a: End, b: End) -> String {
    match (a, b) {
        (_, End::Ground) => volts(a),
        (End::Ground, _) => format!("-{}", volts(b)),
        _ => format!("{} - {}", volts(a), volts(b)),
    }
}
/// The same as a factor or argument.
fn drop(a: End, b: End) -> String {
    let s = across(a, b);
    if s.contains([' ', '-']) { format!("({s})") } else { s }
}

struct Writer<'p, 'd> {
    plan: &'p Plan<'d>,
    cluster: usize,
    written_out: usize,
    out: String,
    /// Does not change while Newton iterates.
    straight: System,
    /// Does.
    bent: System,
    /// Evaluates the bent elements at the present voltages.
    evaluate: String,
    /// Lives as long as the solver runs.
    declare: String,
    /// Holds when every piecewise element is still on the piece it was solved on.
    pieces: Vec<String>,
    /// What must hold besides for a round to be the last one: it went all the way.
    treads: Vec<String>,
    /// Holds when all bent elements are capacitors that happen to be constant.
    constant: Option<Vec<String>>,
    /// After the last round.
    finish: String,
    meters: BTreeMap<usize, Sum>,
}

/// Body of the solver of a cluster; the same for clusters that are built alike.
pub fn body(plan: &Plan, cluster: usize, written_out: usize) -> String {
    let mut w = Writer {
        plan,
        cluster,
        written_out,
        out: String::new(),
        straight: System::default(),
        bent: System::default(),
        evaluate: String::new(),
        declare: String::new(),
        pieces: Vec::new(),
        treads: Vec::new(),
        constant: Some(Vec::new()),
        finish: String::new(),
        meters: BTreeMap::new(),
    };
    w.collect();
    w.write()
}

impl Writer<'_, '_> {
    fn this(&self) -> &Cluster {
        &self.plan.clusters[self.cluster]
    }
    fn end(&self, n: NodeId) -> End {
        let c = self.this();
        match self.plan.home(n) {
            None => End::Ground,
            Some((k, i)) if k == self.cluster => End::Free(i),
            Some(_) => End::Fixed(self.plan.position(self.cluster, n) - c.at),
        }
    }
    fn measure(&mut self, kind: MeterKind, plus: bool, term: &str) {
        if let Some(m) = self.plan.meter(self.cluster, kind) {
            let first = self.this().meters.start;
            self.meters.entry(m - first).or_default().add(plus, term);
        }
    }
    /// Counts a current from `a` to `b` as drawn from the supply nodes it leaves.
    fn draw(&mut self, a: NodeId, b: NodeId, i: &str) {
        self.measure(MeterKind::Draw(a), true, i);
        self.measure(MeterKind::Draw(b), false, i);
    }
    /// Counts a current through an element from terminal `a` to terminal `b`: as
    /// drawn from supply nodes, and as entering its part at the supply pin.
    fn flow(&mut self, e: &PlacedElement, a: usize, b: usize, i: &str) {
        self.draw(e.nodes[a], e.nodes[b], i);
        for (terminal, enters) in [(a, true), (b, false)] {
            if self.plan.is_supply_terminal(e, terminal) {
                self.measure(MeterKind::Amps(e.part), enters, i);
            }
        }
    }
    /// The own current and voltage of the i-th element, when they are those of its part. A
    /// steep current is watched in any case.
    fn stress(&mut self, i: usize, e: &PlacedElement, amps: &str, volts: &str) {
        let first = self.plan.clusters[self.cluster].elements.start;
        if e.is_steep() {
            self.measure(MeterKind::Steep(first + i), true, amps);
        } else if let Some(backwards) = e.counted {
            self.measure(MeterKind::Through(e.part), !backwards, amps);
        } else if e.beside.is_some() {
            self.measure(MeterKind::Beside(first + i), true, amps);
        }
        if e.bears_volts_beside() {
            self.measure(MeterKind::VoltsBeside(first + i), true, volts);
        }
        if e.measured {
            self.measure(MeterKind::Volts(e.part), true, volts);
        }
    }

    fn collect(&mut self) {
        let plan = self.plan;
        let c = &plan.clusters[self.cluster];
        let (mut card, mut store, mut coil) = (0, 0, c.nodes.len());
        for (i, e) in plan.elements[c.elements.clone()].iter().enumerate() {
            self.element(i, e, card, store, coil);
            card += card_size(e.kind);
            store += (e.kind == ElementKind::Capacitor) as usize;
            coil += currents(e.kind);
        }
        for (i, t) in plan.ties[c.ties.clone()].iter().enumerate() {
            let (a, b) = (self.end(t.from), self.end(t.to));
            self.straight.line(a, b, &format!("s->ties[{i}].g"), Some(&format!("s->ties[{i}].k")));
            // What flows here is measured with the pins; only what leaves a supply
            // node towards a load of the cluster is not.
            if t.kind == TieKind::Load {
                let i = format!("(s->ties[{i}].g * {} + s->ties[{i}].k)", drop(a, b));
                self.draw(t.from, t.to, &i);
            }
        }
        for w in &plan.watches[c.watches.clone()] {
            if let WatchKind::Powered(part) = w.kind {
                self.measure(MeterKind::Volts(part), true, &drop(self.end(w.at), self.end(w.ground)));
            }
        }
    }

    /// A constant capacitance between two nodes.
    fn capacitance(&mut self, a: End, b: End, name: &str, farads: &str) {
        if a == b {
            let _ = write!(self.out, "const double g{name} = 0;\nconst double k{name} = 0;\n");
            return;
        }
        let past = |e: End| match e {
            End::Ground => None,
            End::Free(i) | End::Fixed(i) => Some(format!("s->past[{i}]")),
        };
        let from = match (past(a), past(b)) {
            (Some(a), Some(b)) => format!("({a} - {b})"),
            (Some(a), None) => a,
            (None, Some(b)) => format!("-{b}"),
            (None, None) => unreachable!("only ground has no past"),
        };
        let _ = write!(self.out, "const double g{name} = {farads} * s->rate;\nconst double k{name} = -{farads} * {from};\n");
        self.straight.line(a, b, &format!("g{name}"), Some(&format!("k{name}")));
    }

    fn element(&mut self, i: usize, e: &PlacedElement, card: usize, store: usize, coil: usize) {
        use ElementKind::*;
        let ends: Vec<End> = e.carrying().map(|n| self.end(n)).collect();
        let (a, b) = (ends[0], ends[1]);
        let _ = writeln!(self.out, "/* {} */", e.kind.name());
        if !matches!(e.kind, Capacitor) && e.bends() {
            self.constant = None;
        }
        let typed = |t: &str| format!("const nh_{t} *const e{i} = (const nh_{t} *)(s->card + {card});\n");
        match e.kind {
            Switch if e.limited => {
                self.out += &typed("throttle");
                let _ = writeln!(self.declare, "int z{i} = NH_FRESH;\nnh_line l{i};");
                let _ = writeln!(self.evaluate, "l{i} = nh_throttled(e{i}, {}, &z{i});", across(a, b));
                self.pieces.push(format!("nh_throttle_zone(e{i}, {}) == z{i}", across(a, b)));
                self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = l{i}.g * d{i} + l{i}.k;\n", across(a, b));
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("i{i} * d{i}"));
            }
            Resistor | Switch => {
                let _ = writeln!(self.out, "const double g{i} = s->card[{card}];");
                self.straight.line(a, b, &format!("g{i}"), None);
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = g{i} * d{i};\n", across(a, b));
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("i{i} * d{i}"));
            }
            Inductor => {
                self.out += &typed("coil");
                let _ = writeln!(self.out, "const double g{i} = 1 / (e{i}->henries * s->rate + e{i}->dcr);");
                let _ = writeln!(self.out, "const double k{i} = g{i} * e{i}->henries * s->past[{coil}];");
                self.straight.line(a, b, &format!("g{i}"), Some(&format!("k{i}")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = g{i} * d{i} + k{i};\n", across(a, b));
                let _ = writeln!(self.finish, "s->y[{coil}] = i{i};");
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("e{i}->dcr * i{i} * i{i}"));
            }
            Supply => {
                self.out += &typed("supply");
                let _ = write!(self.out, "const double g{i} = e{i}->siemens;\nconst double k{i} = -g{i} * e{i}->volts;\n");
                self.straight.line(a, b, &format!("g{i}"), Some(&format!("k{i}")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = g{i} * d{i} + k{i};\n", across(a, b));
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("(e{i}->volts - d{i}) * -i{i}"));
                if e.feeds {
                    self.measure(MeterKind::Source, false, &format!("i{i}"));
                    self.measure(MeterKind::Power, false, &format!("i{i} * e{i}->volts"));
                }
            }
            Load => {
                self.out += &typed("sink");
                let _ = write!(self.declare, "int z{i} = -1;\nnh_line l{i};\n");
                let _ = writeln!(self.evaluate, "l{i} = nh_fade(e{i}->amps, e{i}->per_volt, {}, &z{i});", across(a, b));
                self.pieces.push(format!("nh_sink_zone(e{i}->per_volt, {}) == z{i}", across(a, b)));
                self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = l{i}.g * d{i} + l{i}.k;\n", across(a, b));
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("i{i} * d{i}"));
            }
            Capacitor => {
                self.out += &typed("store");
                if let Some(c) = &mut self.constant {
                    c.push(format!("e{i}->per_half == 0"));
                }
                // The voltage inside is that at the terminals less what the series
                // resistance takes.
                let _ = write!(
                    self.declare,
                    "double n{i} = {} - e{i}->esr * s->took[{store}] * s->per_span, r{i};\nnh_charge q{i};\nnh_line l{i};\n",
                    across(a, b)
                );
                let _ = write!(
                    self.evaluate,
                    "q{i} = nh_fill(e{i}, s->inner[{store}], n{i});\n\
                     r{i} = 1 / (1 + s->rate * q{i}.farads * e{i}->esr);\n\
                     l{i}.g = s->rate * q{i}.farads * r{i};\n\
                     l{i}.k = (s->rate * (q{i}.coulombs - q{i}.farads * n{i}) - s->back * s->took[{store}]) * r{i};\n"
                );
                self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(
                    self.finish,
                    "const double d{i} = {};\nconst double i{i} = l{i}.g * d{i} + l{i}.k;\n\
                     s->inner_next[{store}] = d{i} - e{i}->esr * i{i};\n\
                     s->took_next[{store}] = q{i}.coulombs + q{i}.farads * (s->inner_next[{store}] - n{i});\n",
                    across(a, b)
                );
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("e{i}->esr * i{i} * i{i}"));
            }
            Diode => {
                self.out += &typed("diode");
                self.capacitance(a, b, &format!("{i}c"), &format!("e{i}->cj"));
                let _ = writeln!(self.declare, "nh_line l{i};");
                if let Some(bridge) = e.boots {
                    self.boots(i, (a, b), bridge);
                    return;
                }
                let _ = writeln!(self.evaluate, "l{i} = nh_conduct(e{i}, {});", across(a, b));
                self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = l{i}.g * d{i} + l{i}.k;\n", across(a, b));
                self.flow(e, 0, 1, &format!("(i{i} + g{i}c * d{i} + k{i}c)"));
                let volts = self.blocked(i, e).unwrap_or(format!("d{i}"));
                self.stress(i, e, &format!("i{i}"), &volts);
                self.measure(MeterKind::Heat(e.part), true, &format!("i{i} * d{i}"));
            }
            Nmos | Pmos => self.transistor(i, e, &ends, &typed("fet")),
            Bridge => {
                let (card, function) = if e.pair.is_some() { ("duo", "nh_pair") } else { ("leg", "nh_switch") };
                self.out += &typed(card);
                let low = ends[2];
                let guess = self.choke_amps(e);
                let _ = writeln!(self.declare, "nh_twin p{i};\nnh_tread z{i} = {{.amps = {guess}, .zone = -1}};");
                let _ = writeln!(self.evaluate, "p{i} = {function}(e{i}, {}, {}, &z{i});", across(a, low), across(b, low));
                self.treads.push(format!("!z{i}.cut"));
                if e.pair.is_none() {
                    self.pieces.push(format!("nh_leg_zone(e{i}, {}, {}, &z{i}) == z{i}.zone", across(a, low), across(b, low)));
                }
                self.bent.plane(a, b, (a, b, low), &format!("p{i}.high"));
                self.bent.plane(low, b, (a, b, low), &format!("p{i}.low"));
                let _ = write!(
                    self.finish,
                    "const double d{i} = {};\nconst double o{i} = {};\n\
                     const double i{i} = p{i}.high.g1 * d{i} + p{i}.high.g2 * o{i} + p{i}.high.k;\n\
                     const double j{i} = p{i}.low.g1 * d{i} + p{i}.low.g2 * o{i} + p{i}.low.k;\n",
                    across(a, low),
                    across(b, low)
                );
                self.flow(e, 0, 1, &format!("i{i}"));
                self.flow(e, 2, 1, &format!("j{i}"));
                self.stress(i, e, &format!("(i{i} + j{i})"), &format!("d{i}"));
                match e.pair {
                    None => self.measure(MeterKind::Heat(e.part), true, &format!("(i{i} * (d{i} - o{i}) - j{i} * o{i})")),
                    Some(pair) => self.share_between(i, pair),
                }
            }
            Dcmotor => {
                self.out += &typed("rotor");
                let _ = writeln!(self.out, "const double g{i} = 1 / (e{i}->henries * s->rate + e{i}->ohms);");
                let _ = writeln!(self.out, "const double k{i} = g{i} * (e{i}->henries * s->past[{coil}] - e{i}->volts);");
                self.straight.line(a, b, &format!("g{i}"), Some(&format!("k{i}")));
                let _ = write!(self.finish, "const double d{i} = {};\nconst double i{i} = g{i} * d{i} + k{i};\n", across(a, b));
                let _ = writeln!(self.finish, "s->y[{coil}] = i{i};");
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                self.measure(MeterKind::Heat(e.part), true, &format!("e{i}->ohms * i{i} * i{i}"));
            }
            Pmsm => {
                // The star point lies at the mean of the terminals, because neither the currents
                // nor what turning induces have a sum. So each pair of terminals sees a third.
                self.out += &typed("star");
                let _ = writeln!(self.out, "const double g{i} = 1 / (e{i}->henries * s->rate + e{i}->ohms);");
                let _ = writeln!(self.out, "const double t{i} = g{i} / 3;");
                for (n, x) in ends.iter().enumerate() {
                    let _ =
                        writeln!(self.out, "const double k{i}_{n} = g{i} * (e{i}->henries * s->past[{}] - e{i}->volts[{n}]);", coil + n);
                    self.straight.constant(*x, true, &format!("k{i}_{n}"));
                    self.straight.line(*x, ends[(n + 1) % 3], &format!("t{i}"), None);
                }
                let _ = writeln!(self.finish, "const double n{i} = ({} + {} + {}) / 3;", volts(ends[0]), volts(ends[1]), volts(ends[2]));
                for (n, x) in ends.iter().enumerate() {
                    let _ = writeln!(self.finish, "const double i{i}_{n} = g{i} * ({} - n{i}) + k{i}_{n};", volts(*x));
                    let _ = writeln!(self.finish, "s->y[{}] = i{i}_{n};", coil + n);
                    let amps = format!("i{i}_{n}");
                    self.measure(MeterKind::Draw(e.nodes[n]), true, &amps);
                    if self.plan.is_supply_terminal(e, n) {
                        self.measure(MeterKind::Amps(e.part), true, &amps);
                    }
                }
                let _ = writeln!(self.finish, "const double q{i} = i{i}_0 * i{i}_0 + i{i}_1 * i{i}_1 + i{i}_2 * i{i}_2;");
                self.stress(i, e, &format!("sqrt(q{i} * 2 / 3)"), &format!("({})", across(a, b)));
                self.measure(MeterKind::Heat(e.part), true, &format!("e{i}->ohms * q{i}"));
            }
            Battery => {
                self.out += &typed("cell");
                let (slow, used) = (coil, coil + 1);
                let _ = write!(
                    self.out,
                    "const nh_line h{i} = nh_hold(e{i}, s->y[{used}]);\n\
                     const double z{i} = e{i}->r1 / (1 + e{i}->r1 * e{i}->c1 * s->rate);\n\
                     const double g{i} = 1 / (e{i}->ohms + z{i} + h{i}.g / s->rate);\n\
                     const nh_line n{i} = {{g{i}, g{i} * (z{i} * e{i}->c1 * s->past[{slow}] + h{i}.g * s->past[{used}] / s->rate - h{i}.k)}};\n"
                );
                let _ = writeln!(self.declare, "nh_line l{i};\nint x{i};");
                let _ = writeln!(self.evaluate, "x{i} = nh_blocks(e{i}, n{i}, {});\nl{i} = x{i} ? (nh_line){{0, 0}} : n{i};", across(a, b));
                self.pieces.push(format!("nh_blocks(e{i}, n{i}, {}) == x{i}", across(a, b)));
                self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(
                    self.finish,
                    "const double d{i} = {};\nconst double i{i} = l{i}.g * d{i} + l{i}.k;\n\
                     const double w{i} = z{i} * (e{i}->c1 * s->past[{slow}] - i{i});\n\
                     s->y[{slow}] = w{i};\ns->y[{used}] = (s->past[{used}] - i{i}) / s->rate;\n",
                    across(a, b)
                );
                self.flow(e, 0, 1, &format!("i{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
                if e.feeds {
                    self.measure(MeterKind::Source, false, &format!("i{i}"));
                    self.measure(MeterKind::Power, false, &format!("i{i} * d{i}"));
                }
                let heat = format!("(e{i}->ohms * i{i} * i{i} + (e{i}->r1 > 0 ? w{i} * w{i} / e{i}->r1 : 0))");
                self.measure(MeterKind::Heat(e.part), true, &heat);
            }
            Opamp | Sense => self.amplifier(i, e, &ends, coil, &typed("amp")),
            Npn | Pnp => self.bipolar(i, e, &ends, &typed("bjt")),
            Ldo => {
                self.out += &typed("ldo");
                let gnd = ends[2];
                let _ = write!(self.declare, "nh_footing z{i} = {{-1, 0, 0}};\nint y{i} = -1;\nnh_plane p{i};\nnh_line l{i};\n");
                let _ = writeln!(self.evaluate, "p{i} = nh_regulate(e{i}, {}, {}, &z{i});", across(a, gnd), across(b, gnd));
                let _ = writeln!(self.evaluate, "l{i} = nh_fade(e{i}->iq, 1 / NH_IQ_VOLTS, {}, &y{i});", across(a, gnd));
                self.pieces.push(format!("nh_regulator_zone(e{i}, {}, {}) == z{i}.zone", across(a, gnd), across(b, gnd)));
                self.pieces.push(format!("nh_sink_zone(1 / NH_IQ_VOLTS, {}) == y{i}", across(a, gnd)));
                self.bent.plane(a, b, (a, b, gnd), &format!("p{i}"));
                self.bent.line(a, gnd, &format!("l{i}.g"), Some(&format!("l{i}.k")));
                let _ = write!(
                    self.finish,
                    "const double d{i} = {};\nconst double o{i} = {};\n\
                     const double i{i} = p{i}.g1 * d{i} + p{i}.g2 * o{i} + p{i}.k;\n\
                     const double j{i} = l{i}.g * d{i} + l{i}.k;\n",
                    across(a, gnd),
                    across(b, gnd)
                );
                self.flow(e, 0, 1, &format!("i{i}"));
                self.flow(e, 0, 2, &format!("j{i}"));
                self.stress(i, e, &format!("i{i}"), &format!("(d{i} - o{i})"));
                self.measure(MeterKind::Heat(e.part), true, &format!("i{i} * (d{i} - o{i}) + j{i} * d{i}"));
            }
        }
    }

    /// A diode on the board for which another stands below a mean blocks in every period what stands above it there, and not
    /// only the mean of that.
    fn blocked(&self, i: usize, e: &PlacedElement) -> Option<String> {
        let own = self.this().elements.clone();
        let stands = self.plan.elements[own.clone()].iter().filter_map(|x| x.stands);
        let bridge = stands.filter(|s| s.diode == own.start + i).map(|s| s.bridge).find(|b| own.contains(b))?;
        let above = self.end(self.plan.elements[bridge].nodes[0]);
        let across = across(self.end(e.nodes[0]), above);
        Some(format!("(e{}->high > 0 ? {across} : d{i})", bridge - own.start))
    }

    fn amplifier(&mut self, i: usize, e: &PlacedElement, ends: &[End], coil: usize, typed: &str) {
        self.out += typed;
        let (plus, minus, out) = (ends[0], ends[1], ends[2]);
        let supply = ends.len() - 2;
        let (vcc, vee) = (ends[supply], ends[supply + 1]);
        let refers = if e.kind == ElementKind::Sense { ends[3] } else { vee };
        let v = |s: &str| format!("(const double[4]){{{s}}}");
        let here = v(&format!("{}, {}, {}, {}", across(plus, minus), across(vcc, vee), across(out, vee), across(refers, vee)));
        let _ = write!(self.declare, "nh_push p{i};\nnh_stand z{i} = {{.zone = -1}};\n");
        let _ = writeln!(self.evaluate, "p{i} = nh_push_on(e{i}, s->rate, s->past[{coil}], {here}, &z{i});");
        self.pieces.push(format!("nh_amp_zone(e{i}, s->rate, s->past[{coil}], {here}) == z{i}.zone"));
        for (rail, name) in [(vcc, "up"), (vee, "down")] {
            for (row, leaves) in [(rail, true), (out, false)] {
                let g = |n: usize| format!("p{i}.{name}.g[{n}]");
                for (of, n) in [(plus, 0), (vcc, 1), (out, 2), (refers, 3)] {
                    self.bent.depends(row, of, leaves, &g(n));
                }
                self.bent.depends(row, minus, !leaves, &g(0));
                self.bent.depends(row, vee, !leaves, &format!("({} + {} + {})", g(1), g(2), g(3)));
                self.bent.constant(row, leaves, &format!("p{i}.{name}.k"));
            }
        }
        let _ = write!(
            self.finish,
            "const double *const across{i} = {here};\ns->y[{coil}] = nh_total(&p{i}.inner, across{i});\n\
             const double i{i} = nh_total(&p{i}.up, across{i}), j{i} = nh_total(&p{i}.down, across{i});\n"
        );
        self.flow(e, supply, 2, &format!("i{i}"));
        self.flow(e, supply + 1, 2, &format!("j{i}"));
        self.stress(i, e, &format!("(i{i} + j{i})"), &format!("across{i}[2]"));
        self.measure(MeterKind::Heat(e.part), true, &format!("(i{i} * (across{i}[1] - across{i}[2]) - j{i} * across{i}[2])"));
        // What it takes for itself, and its inputs, as long as there is some voltage for that.
        let quiet = [
            ("iq", supply, supply + 1),
            ("sinks", 0, supply + 1),
            ("sinks", 1, supply + 1),
            ("sources", supply, 0),
            ("sources", supply, 1),
        ];
        for (n, (amps, from, to)) in quiet.into_iter().enumerate() {
            let (x, y) = (ends[from], ends[to]);
            let _ = write!(self.declare, "nh_line l{i}_{n};\nint y{i}_{n} = -1;\n");
            let _ = writeln!(self.evaluate, "l{i}_{n} = nh_fade(e{i}->{amps}, 1 / NH_IQ_VOLTS, {}, &y{i}_{n});", across(x, y));
            self.pieces.push(format!("nh_sink_zone(1 / NH_IQ_VOLTS, {}) == y{i}_{n}", across(x, y)));
            self.bent.line(x, y, &format!("l{i}_{n}.g"), Some(&format!("l{i}_{n}.k")));
            let _ = writeln!(self.finish, "const double i{i}_{n} = l{i}_{n}.g * {} + l{i}_{n}.k;", drop(x, y));
            self.flow(e, from, to, &format!("i{i}_{n}"));
            self.measure(MeterKind::Heat(e.part), true, &format!("i{i}_{n} * {}", drop(x, y)));
        }
    }

    /// The forecast of the current that leaves the middle of a bridge through its coil or motor.
    fn choke_amps(&self, e: &PlacedElement) -> String {
        let c = self.this();
        let Some(place) = e.choke.and_then(|x| c.coils.iter().position(|i| *i == x)) else { return "0".into() };
        let first = c.nodes.len() + place;
        let choke = &self.plan.elements[e.choke.unwrap()];
        match (choke.kind, e.choke_end) {
            (ElementKind::Pmsm, phase) => format!("s->y[{}]", first + phase),
            (ElementKind::Inductor | ElementKind::Dcmotor, 0) => format!("s->y[{first}]"),
            (ElementKind::Inductor | ElementKind::Dcmotor, _) => format!("-s->y[{first}]"),
            _ => unreachable!("only these keep a current flowing"),
        }
    }

    /// A diode that charges the floating supply of a driver. While the mean of the bridge is taken, that supply lies on the mean of the middle: the diode
    /// conducts only as long as the lower transistor or its diode does, and then sees what is between both ends of the supply.
    fn boots(&mut self, i: usize, (a, b): (End, End), bridge: usize) {
        let elements = self.this().elements.clone();
        let e = &self.plan.elements[elements.start + i];
        let x = &self.plan.elements[bridge];
        let [high, middle, low] = [0, 1, 2].map(|n| self.end(x.nodes[n]));
        let card: usize = self.plan.elements[elements.start..bridge].iter().map(|e| card_size(e.kind)).sum();
        let _ = writeln!(self.out, "const nh_duo *const duo{i} = (const nh_duo *)(s->card + {card});");
        let amps = self.choke_amps(x);
        let _ = writeln!(self.declare, "nh_plane p{i};\nconst nh_refill r{i} = nh_refills(duo{i}, {}, {amps});", across(high, low));
        let (seen, lift) = (across(a, b), across(middle, low));
        let _ = writeln!(self.evaluate, "l{i} = nh_filled(e{i}, &r{i}, {seen} + (duo{i}->even ? {lift} : 0));");
        let _ = writeln!(self.evaluate, "p{i} = (nh_plane){{duo{i}->even ? l{i}.g : 0, 0, 0}};");
        self.bent.line(a, b, &format!("l{i}.g"), Some(&format!("l{i}.k")));
        self.bent.plane(a, b, (middle, middle, low), &format!("p{i}"));
        let _ = write!(
            self.finish,
            "const double d{i} = {seen};\nconst double o{i} = duo{i}->even ? {lift} : 0;\n\
             const double i{i} = l{i}.g * d{i} + p{i}.g1 * o{i} + l{i}.k;\n"
        );
        self.flow(e, 0, 1, &format!("(i{i} + g{i}c * d{i} + k{i}c)"));
        // Backwards it sees the most while the upper one conducts.
        let volts = format!("(duo{i}->even ? d{i} + {} : d{i})", drop(middle, high));
        self.stress(i, e, &format!("i{i}"), &volts);
        self.measure(MeterKind::Heat(e.part), true, &format!("nh_filling(e{i}, &r{i}, d{i} + o{i})"));
    }

    /// The two transistors that a bridge stands for show what each of them has on the mean:
    /// whatever flows out of the middle while it conducts, and the whole voltage while not.
    fn share_between(&mut self, i: usize, pair: usize) {
        let p = &self.plan.pairs[pair];
        let _ = writeln!(self.finish, "const nh_mean h{i} = e{i}->even ? nh_weigh(e{i}, d{i}, i{i} + j{i}) : (nh_mean){{0}};");
        for (fet, name) in p.fets.into_iter().zip(["high", "low"]) {
            let part = self.plan.elements[fet].part;
            self.measure(MeterKind::Heat(part), true, &format!("h{i}.{name}"));
            self.measure(MeterKind::Steep(fet), true, &format!("h{i}.{name}_amps"));
            self.measure(MeterKind::Idle(fet), true, &format!("h{i}.{name}_idle"));
            if self.plan.elements[fet].beside.is_some() {
                self.measure(MeterKind::VoltsBeside(fet), true, &format!("h{i}.{name}_volts"));
            }
            if self.plan.elements[fet].measured {
                self.measure(MeterKind::Volts(part), true, &format!("h{i}.{name}_volts"));
            }
        }
        if let Some(shunt) = p.shunt {
            self.measure(MeterKind::Heat(self.plan.elements[shunt].part), true, &format!("h{i}.shunt"));
        }
    }

    fn transistor(&mut self, i: usize, e: &PlacedElement, ends: &[End], typed: &str) {
        let (d, g, s) = (ends[0], ends[1], ends[2]);
        self.out += typed;
        for (a, b, c) in [(g, s, "cgs"), (g, d, "cgd"), (d, s, "cds")] {
            self.capacitance(a, b, &format!("{i}{}", &c[1..]), &format!("e{i}->{c}"));
        }
        let _ = write!(self.declare, "int z{i} = 0;\nnh_plane p{i};\nnh_line l{i};\n");
        // A p-channel transistor is the mirror image: its channel current runs from
        // source to drain, its body diode from drain to source.
        let n = e.kind == ElementKind::Nmos;
        let (gate, channel, body) = match n {
            true => (across(g, s), across(d, s), across(s, d)),
            false => (across(s, g), across(s, d), across(d, s)),
        };
        let _ = writeln!(self.evaluate, "p{i} = nh_channel(e{i}, {gate}, {channel}, &z{i});");
        let _ = writeln!(self.evaluate, "l{i} = nh_forward(&e{i}->body, {body});");
        if n {
            self.bent.plane(d, s, (g, d, s), &format!("p{i}"));
            self.bent.line(s, d, &format!("l{i}.g"), Some(&format!("l{i}.k")));
        } else {
            self.bent.mirrored_plane(s, d, (g, d, s), &format!("p{i}"));
            self.bent.line(d, s, &format!("l{i}.g"), Some(&format!("l{i}.k")));
        }
        let _ = write!(
            self.finish,
            "const double d{i} = {channel};\n\
             const double i{i} = p{i}.g1 * ({gate}) + p{i}.g2 * d{i} + p{i}.k;\n\
             const double j{i} = l{i}.g * -d{i} + l{i}.k;\n"
        );
        let through = format!("(i{i} - j{i})");
        let (from, to) = if n { (0, 2) } else { (2, 0) };
        self.flow(e, from, to, &through);
        for (a, b, c) in [(1, 2, "gs"), (1, 0, "gd"), (0, 2, "ds")] {
            self.flow(e, a, b, &format!("(g{i}{c} * {} + k{i}{c})", drop(ends[a], ends[b])));
        }
        self.stress(i, e, &through, &format!("d{i}"));
        let first = self.this().elements.start;
        self.measure(MeterKind::Gate(first + i), true, &drop(ends[1], ends[2]));
        self.measure(MeterKind::Heat(e.part), true, &format!("{through} * d{i}"));
    }

    fn bipolar(&mut self, i: usize, e: &PlacedElement, ends: &[End], typed: &str) {
        let (c, b, m) = (ends[0], ends[1], ends[2]);
        self.out += typed;
        for (x, y, name) in [(b, m, "cbe"), (b, c, "cbc")] {
            self.capacitance(x, y, &format!("{i}{}", &name[1..]), &format!("e{i}->{name}"));
        }
        let _ = writeln!(self.declare, "nh_two p{i};");
        // A pnp transistor is the mirror image: its currents leave the emitter.
        let n = e.kind == ElementKind::Npn;
        let (base, collector) = if n { (across(b, m), across(c, m)) } else { (across(m, b), across(m, c)) };
        let _ = writeln!(self.evaluate, "p{i} = nh_transport(e{i}, {base}, {collector});");
        for (from, name) in [(c, "c"), (b, "b")] {
            if n {
                self.bent.plane(from, m, (b, c, m), &format!("p{i}.{name}"));
            } else {
                self.bent.mirrored_plane(m, from, (b, c, m), &format!("p{i}.{name}"));
            }
        }
        let _ = write!(self.finish, "const double o{i} = {base};\nconst double d{i} = {collector};\n");
        for (terminal, current, name) in [(0, "i", "c"), (1, "j", "b")] {
            let _ = writeln!(self.finish, "const double {current}{i} = p{i}.{name}.g1 * o{i} + p{i}.{name}.g2 * d{i} + p{i}.{name}.k;");
            let (from, to) = if n { (terminal, 2) } else { (2, terminal) };
            self.flow(e, from, to, &format!("{current}{i}"));
        }
        for (x, y, name) in [(1, 2, "be"), (1, 0, "bc")] {
            self.flow(e, x, y, &format!("(g{i}{name} * {} + k{i}{name})", drop(ends[x], ends[y])));
        }
        self.stress(i, e, &format!("i{i}"), &format!("d{i}"));
        let first = self.this().elements.start;
        self.measure(MeterKind::Gate(first + i), true, &drop(ends[1], ends[2]));
        self.measure(MeterKind::Heat(e.part), true, &format!("(i{i} * d{i} + j{i} * o{i})"));
    }

    fn write(mut self) -> String {
        let c = &self.plan.clusters[self.cluster];
        let (n, linear) = (c.nodes.len(), c.linear);
        let mut out = std::mem::take(&mut self.out);

        // Structure of the matrix, fill-in included.
        let mut full = vec![vec![false; n]; n];
        for (i, row) in full.iter_mut().enumerate() {
            row[i] = true;
        }
        for (i, j) in self.straight.matrix.keys().chain(self.bent.matrix.keys()) {
            full[*i][*j] = true;
        }
        for p in 0..n {
            for i in p + 1..n {
                for j in p + 1..n {
                    full[i][j] |= full[i][p] && full[p][j];
                }
            }
        }
        for i in 0..n {
            self.straight.matrix.entry((i, i)).or_default().add(true, &format!("s->siemens[{i}]"));
            self.straight.right.entry(i).or_default().add(true, &format!("s->amps[{i}]"));
        }

        for (i, row) in full.iter().enumerate() {
            for j in (0..n).filter(|j| row[*j]) {
                let sum = self.straight.matrix.remove(&(i, j)).unwrap_or_default();
                let _ = writeln!(out, "double a{i}_{j} = {};", sum.text());
            }
            let _ = writeln!(out, "double b{i} = {};", self.straight.right[&i].text());
        }
        let shape = Shape::of(full, linear, self.written_out);
        for p in 0..linear {
            shape.eliminate(&mut out, p);
        }

        let mut names: Vec<String> = Vec::new();
        for i in linear..n {
            names.push(format!("v{i} = s->y[{i}]"));
        }
        if linear < n {
            let _ = writeln!(out, "double {};", names.join(", "));
        }
        out += &self.declare;
        let answers = self.answers(&shape);
        if linear < n {
            self.rounds(&mut out, &shape, &answers);
        } else {
            out += &format!("const int round = 1;\n{answers}");
        }
        for p in (0..linear).rev() {
            let terms: String = (p + 1..n).filter(|j| shape.full[p][*j]).map(|j| format!(" - a{p}_{j} * v{j}")).collect();
            let _ = writeln!(out, "const double v{p} = (b{p}{terms}) * a{p};");
        }
        for i in 0..n {
            let _ = writeln!(out, "s->y[{i}] = v{i};");
        }
        out += &self.finish;
        for i in 0..self.plan.clusters[self.cluster].meters.len() {
            let sum = self.meters.remove(&i).unwrap_or_default();
            let _ = writeln!(out, "s->meters[{i}] = {};", sum.text());
        }
        out += "return round;\n";
        let first_rail = n + c.coils.len();
        let rails: String = (first_rail..first_rail + c.rails.len()).map(|r| format!("const double u{r} = s->y[{r}];\n")).collect();
        tidy(rails + &out)
    }

    /// Newton's method on the nodes that meet bent characteristics.
    fn rounds(&mut self, out: &mut String, shape: &Shape, answers: &str) {
        let (full, linear, late, n) = (&shape.full, shape.linear, shape.late, shape.full.len());
        *out += "int round = 1;\nfor (;; round++) {\n";
        *out += &self.evaluate;
        if late < n {
            let _ = writeln!(out, "double late[{0}][{0}], late_pivot[{0}], late_known[{0}], late_volts[{0}];", n - late);
        }
        for (i, row) in full.iter().enumerate().skip(linear) {
            let declare = |other: usize| if i.min(other) >= late { "" } else { "double " };
            for j in (linear..n).filter(|j| row[*j]) {
                let mut sum = Sum(format!("a{i}_{j}"));
                if let Some(s) = self.bent.matrix.remove(&(i, j)) {
                    sum.0 += &format!(" + ({})", s.text());
                }
                let _ = writeln!(out, "{}{} = {};", declare(j), shape.entry("m", i, j), sum.text());
            }
            let mut sum = Sum(format!("b{i}"));
            if let Some(s) = self.bent.right.remove(&i) {
                sum.0 += &format!(" + ({})", s.text());
            }
            let _ = writeln!(out, "{}{} = {};", declare(i), shape.known("m", i), sum.text());
        }
        for p in linear..late {
            shape.eliminate(out, p);
        }
        if late < n {
            let _ = writeln!(out, "nh_take_apart({}, &late[0][0], late_pivot, late_known, late_volts);", n - late);
        }
        for p in (late..n).rev() {
            let _ = writeln!(out, "const double w{p} = late_volts[{}];", p - late);
        }
        for p in (linear..late).rev() {
            let terms: String = (p + 1..n).filter(|j| full[p][*j]).map(|j| format!(" - m{p}_{j} * w{j}")).collect();
            let _ = writeln!(out, "const double w{p} = (r{p}_{terms}) * m{p};");
        }
        let _ = writeln!(out, "double moved = fabs(w{linear} - v{linear});");
        for i in linear + 1..n {
            let _ = writeln!(out, "moved = fabs(w{i} - v{i}) > moved ? fabs(w{i} - v{i}) : moved;");
        }
        *out += "const double way = (round % NH_PATIENCE == 0) == (round > NH_ENDLESS) ? 1 : 0.5;\n";
        for i in linear..n {
            let _ = writeln!(out, "v{i} = way == 1 ? w{i} : (v{i} + w{i}) / 2;");
        }
        let fine = self.this().still / STILL;
        let (still, close) = if fine < 1.0 {
            (format!("{:?}", self.this().still), format!("NH_NEAR * {:?}", fine.sqrt()))
        } else {
            ("NH_STILL".into(), "NH_NEAR".into())
        };
        let mut near = vec![format!("moved < {close}")];
        near.append(&mut self.pieces);
        let mut done = vec![format!("moved < {still}"), format!("({})", near.join(" && "))];
        if let Some(constant) = &self.constant {
            done.push(format!("({} && moved < 1e9)", constant.join(" && ")));
        }
        // A bend moves a little with the voltage above it. A round from just before one to just behind it moves next to
        // nothing, however far away the solution is.
        let gone: String = self.treads.iter().map(|t| format!(" && {t}")).collect();
        let _ = write!(out, "if (way == 1{gone} && ({})) {{\n{answers}break;\n}}\n", done.join(" || "));
        *out += "if (round >= NH_ROUNDS - 1) {\nif (s->swing) {\n";
        for i in linear..n {
            let _ = writeln!(out, "s->swing[(round - NH_ROUNDS + 1) * {n} + {i}] = v{i};");
        }
        *out += "}\nif (round == NH_ROUNDS)\nreturn 0;\n}\n";
        *out += &self.refine();
        *out += "}\n";
    }

    /// How the current drawn from each supply answers its voltage: at once, and at the
    /// end of the step, when the nodes have followed. Uses the factors of the matrix.
    fn answers(&self, shape: &Shape) -> String {
        let c = self.this();
        let full = &shape.full;
        let (n, first, count) = (full.len(), full.len() + c.coils.len(), c.rails.len());
        if count > self.written_out {
            return self.listed_answers(shape);
        }
        let mut out = String::new();
        for rail in 0..count {
            let at = first + rail;
            let sum = |straight: Option<&Sum>, bent: Option<&Sum>, lead: Option<(&str, usize)>| {
                let known = [straight, bent].into_iter().flatten().map(|s| format!("({})", s.text()));
                let pins = lead.map(|(sign, node)| format!("{sign}s->leads[{}]", node * count + rail));
                known.chain(pins).collect::<Vec<_>>().join(" + ")
            };
            for i in 0..n {
                let push = sum(self.straight.pushes.get(&(i, at)), self.bent.pushes.get(&(i, at)), Some(("", i)));
                let _ = writeln!(out, "double t{rail}_{i} = {push};");
            }
            for (i, row) in full.iter().enumerate() {
                for p in (0..i).filter(|p| row[*p]) {
                    let _ = writeln!(out, "t{rail}_{i} -= {} * t{rail}_{p};", shape.factor(i, p));
                }
            }
            for p in (0..n).rev() {
                let entry = |j: usize| shape.entry(shape.letter(p), p, j);
                let terms: String = (p + 1..n).filter(|j| full[p][*j]).map(|j| format!(" - {} * h{rail}_{j}", entry(j))).collect();
                let _ = writeln!(out, "const double h{rail}_{p} = (t{rail}_{p}{terms}) * {};", shape.pivot(p));
            }
            let own = sum(self.straight.draws.get(&(at, None)), self.bent.draws.get(&(at, None)), None);
            let pins: String = (0..n).map(|i| format!(" + s->leads[{}]", i * count + rail)).collect();
            let own = if own.is_empty() { "0".into() } else { own };
            let _ = writeln!(out, "s->at_once[{rail}] = {own}{pins};");
            let later = (0..n).map(|i| {
                let node = Some(i);
                format!(
                    " + ({}) * h{rail}_{i}",
                    sum(self.straight.draws.get(&(at, node)), self.bent.draws.get(&(at, node)), Some(("-", i)))
                )
            });
            let _ = writeln!(out, "s->after[{rail}] = s->at_once[{rail}]{};", later.collect::<String>());
        }
        if count > 1 {
            let _ = write!(out, "if (s->mutual) {{\n{}}}\n", self.mutual(n, first, count));
        }
        out
    }

    /// The same numbers, bit for bit, from lists: written out they grow with the third power of the boards on one line.
    fn listed_answers(&self, shape: &Shape) -> String {
        let c = self.this();
        let full = &shape.full;
        let (n, first, count) = (full.len(), full.len() + c.coils.len(), c.rails.len());
        let text = |s: Option<&Sum>| s.map(|s| s.text().to_string());
        let both = |straight: Option<&Sum>, bent: Option<&Sum>| {
            let known: Vec<String> = [straight, bent].into_iter().flatten().map(|s| format!("({})", s.text())).collect();
            (!known.is_empty()).then(|| known.join(" + "))
        };
        let mut out = String::new();
        let mut list = |name: &str, rows: Vec<Vec<(usize, Vec<String>)>>, values: &[&str]| {
            let (mut from, mut at, mut of) = (vec![0], Vec::new(), vec![Vec::new(); values.len()]);
            for row in rows {
                for (place, texts) in row {
                    at.push(place);
                    of.iter_mut().zip(texts).for_each(|(of, text)| of.push(text));
                }
                from.push(at.len());
            }
            if at.is_empty() {
                // C has no empty arrays.
                at.push(0);
                of.iter_mut().for_each(|of| of.push("0".into()));
            }
            let numbers = |of: &[usize]| of.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
            let _ = writeln!(out, "static const int {name}_from[] = {{{}}}, {name}_at[] = {{{}}};", numbers(&from), numbers(&at));
            for (value, of) in values.iter().zip(of) {
                let _ = writeln!(out, "double {name}{value}[] = {{{}}};", of.join(", "));
            }
        };
        list("below", (0..n).map(|i| (0..i).filter(|p| full[i][*p]).map(|p| (p, vec![shape.factor(i, p)])).collect()).collect(), &[""]);
        list(
            "above",
            (0..n).map(|p| (p + 1..n).filter(|j| full[p][*j]).map(|j| (j, vec![shape.entry(shape.letter(p), p, j)])).collect()).collect(),
            &[""],
        );
        let near = |of: &dyn Fn(usize, usize) -> Option<Vec<String>>, places: usize| -> Vec<Vec<(usize, Vec<String>)>> {
            (0..count).map(|rail| (0..places).filter_map(|i| of(rail, i).map(|text| (i, text))).collect()).collect()
        };
        list(
            "push",
            near(
                &|rail, i| both(self.straight.pushes.get(&(i, first + rail)), self.bent.pushes.get(&(i, first + rail))).map(|t| vec![t]),
                n,
            ),
            &[""],
        );
        let zero = |t: Option<String>| t.unwrap_or_else(|| "0".into());
        let two = |straight: Option<&Sum>, bent: Option<&Sum>| {
            (straight.is_some() || bent.is_some()).then(|| vec![zero(text(straight)), zero(text(bent))])
        };
        let draws = |rail: usize, i: usize| {
            let key = (first + rail, Some(i));
            two(self.straight.draws.get(&key), self.bent.draws.get(&key))
        };
        list("draw", near(&draws, n), &["", "_bent"]);
        let direct = |rail: usize, other: usize| {
            let key = (first + rail, first + other);
            two(self.straight.direct.get(&key), self.bent.direct.get(&key)).filter(|_| rail != other)
        };
        list("direct", near(&direct, count), &["", "_bent"]);
        list("reach", (0..count).map(|rail| self.reach(shape, first, rail).into_iter().map(|i| (i, Vec::new())).collect()).collect(), &[]);
        let own = |rail: usize| zero(both(self.straight.draws.get(&(first + rail, None)), self.bent.draws.get(&(first + rail, None))));
        let _ = writeln!(out, "double own[] = {{{}}};", (0..count).map(own).collect::<Vec<_>>().join(", "));
        let _ = writeln!(out, "double pivot[] = {{{}}};", (0..n).map(|p| shape.pivot(p)).collect::<Vec<_>>().join(", "));
        let _ = writeln!(
            out,
            "nh_answer(s, &(nh_answers){{{n}, {count}, {{below_from, below_at, below, 0}}, {{above_from, above_at, above, 0}}, \
             {{push_from, push_at, push, 0}}, {{draw_from, draw_at, draw, draw_bent}}, {{direct_from, direct_at, direct, direct_bent}}, {{reach_from, reach_at, 0, 0}}, own, pivot}});"
        );
        out
    }

    /// The nodes that a supply touches, itself or through pins, and those that are eliminated after one of them and because of it.
    fn reach(&self, shape: &Shape, first: usize, rail: usize) -> BTreeSet<usize> {
        let (c, at) = (self.this(), first + rail);
        let pushed = [&self.straight, &self.bent].into_iter().flat_map(|s| s.pushes.keys()).filter(|k| k.1 == at).map(|k| k.0);
        let drawn = [&self.straight, &self.bent].into_iter().flat_map(|s| s.draws.keys()).filter(|k| k.0 == at).filter_map(|k| k.1);
        let pins = c.pins.iter().map(|p| &self.plan.pins[*p]).filter(|p| p.high.into_iter().chain([p.low]).any(|to| to == c.rails[rail]));
        let place = |net| c.nodes.iter().position(|x| *x == net);
        let mut out: BTreeSet<usize> = pushed.chain(drawn).chain(pins.filter_map(|p| place(p.net))).collect();
        for (p, row) in shape.full.iter().enumerate() {
            if out.contains(&p) {
                out.extend((p + 1..row.len()).filter(|j| row[*j]));
            }
        }
        out
    }

    /// How much less is drawn from each supply for a volt at another one.
    fn mutual(&self, n: usize, first: usize, count: usize) -> String {
        let mut out = String::new();
        for (rail, other) in (0..count).flat_map(|r| (0..count).map(move |o| (r, o))).filter(|(r, o)| r != o) {
            let _ = write!(out, "s->mutual[{}] = 0", rail * count + other);
            for s in [&self.straight, &self.bent].into_iter().filter_map(|s| s.direct.get(&(first + rail, first + other))) {
                let _ = write!(out, " - ({})", s.text());
            }
            for i in 0..n {
                let known = [&self.straight, &self.bent].into_iter().filter_map(|s| s.draws.get(&(first + rail, Some(i))));
                let known: String = known.map(|s| format!(" - ({})", s.text())).collect();
                let _ = write!(out, " + (s->leads[{}]{known}) * h{other}_{i}", i * count + rail);
            }
            out += ";\n";
        }
        out
    }

    /// Voltages inside the capacitors for the next round.
    fn refine(&self) -> String {
        let mut text = String::new();
        let c = self.this();
        for (i, e) in self.plan.elements[c.elements.clone()].iter().enumerate() {
            if e.kind == ElementKind::Capacitor {
                let v = across(self.end(e.nodes[0]), self.end(e.nodes[1]));
                let _ = writeln!(text, "n{i} = nh_look(n{i}, {v} - e{i}->esr * (l{i}.g * ({v}) + l{i}.k));");
            }
        }
        text
    }
}

impl System {
    /// `i = g1 (c - a) + g2 (c - b) + k` from `from` to `to`.
    fn mirrored_plane(&mut self, from: End, to: End, (a, b, c): (End, End, End), name: &str) {
        let (g1, g2, k) = (format!("{name}.g1"), format!("{name}.g2"), format!("{name}.k"));
        for (row, leaves) in [(from, true), (to, false)] {
            self.depends(row, c, leaves, &format!("({g1} + {g2})"));
            self.depends(row, a, !leaves, &g1);
            self.depends(row, b, !leaves, &g2);
            self.constant(row, leaves, &k);
        }
    }
}

/// Which numbers of the matrix are not 0 once it is taken apart, and what they are called.
struct Shape {
    full: Vec<Vec<bool>>,
    /// The nodes before this one meet nothing that bends.
    linear: usize,
    /// From this node on everything is coupled with everything, as the supplies of many boards on one line are: these numbers stand in
    /// arrays, and loops take them apart. The number of nodes if there are few of them.
    late: usize,
}

impl Shape {
    fn of(full: Vec<Vec<bool>>, linear: usize, written_out: usize) -> Shape {
        let n = full.len();
        let late = (linear..n).find(|q| (*q..n).all(|i| full[i][*q..].iter().all(|x| *x))).unwrap_or(n);
        Shape { full, linear, late: if n - late > written_out { late } else { n } }
    }
    fn letter(&self, p: usize) -> &'static str {
        if p < self.linear { "a" } else { "m" }
    }
    /// Of the matrix while the row before `j` is taken out of those below, or of what is left of it then.
    fn entry(&self, m: &str, i: usize, j: usize) -> String {
        if m == "m" && i.min(j) >= self.late { format!("late[{}][{}]", i - self.late, j - self.late) } else { format!("{m}{i}_{j}") }
    }
    /// How often row `p` was taken from row `i`.
    fn factor(&self, i: usize, p: usize) -> String {
        if p >= self.late { self.entry("m", i, p) } else { format!("f{i}_{p}") }
    }
    /// 1 / what stood on the diagonal.
    fn pivot(&self, p: usize) -> String {
        if p >= self.late { format!("late_pivot[{}]", p - self.late) } else { format!("{}{p}", self.letter(p)) }
    }
    fn known(&self, m: &str, i: usize) -> String {
        match m {
            "a" => format!("b{i}"),
            _ if i >= self.late => format!("late_known[{}]", i - self.late),
            _ => format!("r{i}_"),
        }
    }
    fn eliminate(&self, out: &mut String, p: usize) {
        let (n, m) = (self.full.len(), self.letter(p));
        let _ = writeln!(out, "const double {m}{p} = 1 / {m}{p}_{p};");
        for i in (p + 1..n).filter(|i| self.full[*i][p]) {
            let _ = writeln!(out, "const double f{i}_{p} = {m}{i}_{p} * {m}{p};");
            for j in (p + 1..n).filter(|j| self.full[p][*j]) {
                let _ = writeln!(out, "{} -= f{i}_{p} * {m}{p}_{j};", self.entry(m, i, j));
            }
            let _ = writeln!(out, "{} -= f{i}_{p} * {};", self.known(m, i), self.known(m, p));
        }
    }
}

/// Leaves out constants that nobody uses, and then those that only these have used.
fn tidy(text: String) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let named = |line: usize| lines[line].strip_prefix("const double ").and_then(|l| l.split(' ').next());
    // In which lines a name stands. Sixty boards on one line are one text of megabytes, so it is read once.
    let mut at: HashMap<&str, BTreeSet<usize>> = (0..lines.len()).filter_map(named).map(|name| (name, BTreeSet::new())).collect();
    for (i, line) in lines.iter().enumerate() {
        for name in names(line) {
            if let Some(at) = at.get_mut(name) {
                at.insert(i);
            }
        }
    }
    let mut left = vec![true; lines.len()];
    let mut todo: Vec<usize> = (0..lines.len()).collect();
    while let Some(i) = todo.pop() {
        if !left[i] || named(i).is_none_or(|name| at[name].len() != 1) {
            continue;
        }
        left[i] = false;
        for name in names(lines[i]) {
            if let Some(at) = at.get_mut(name) {
                at.remove(&i);
                todo.extend(at.first().filter(|_| at.len() == 1));
            }
        }
    }
    lines.iter().zip(left).filter(|(_, left)| *left).map(|(line, _)| *line).collect()
}

/// Names and numbers in a text.
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As long as a machine of sixty boards on one line, of which every constant uses the one before it: nobody needs the second chain.
    #[test]
    fn a_long_text_is_tidied_in_no_time() {
        let mut text = String::from("double v = 0;\n");
        for chain in ["a", "b"] {
            let _ = writeln!(text, "const double {chain}0 = s->card[0];");
            (1..20_000).for_each(|i| writeln!(text, "const double {chain}{i} = {chain}{} * v;", i - 1).unwrap());
        }
        text += "/* a1 */\nv = a19999 + b1x;\n";
        let begun = std::time::Instant::now();
        let left = tidy(text.clone());
        assert!(begun.elapsed().as_secs_f64() < 2.0, "{:?}", begun.elapsed());
        assert_eq!(left, text.lines().filter(|l| !l.starts_with("const double b")).map(|l| format!("{l}\n")).collect::<String>());
    }

    /// All boards of a machine of the examples as one circuit.
    fn machine(place: &str) -> crate::machine::Whole {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(place);
        let Ok(nihilo_lang::Found::Machine(p)) = nihilo_lang::Found::load(&root) else { panic!("{} is no machine", root.display()) };
        let c = nihilo_lang::compile_machine(&p);
        let projects: Vec<&nihilo_lang::Project> = c.devices.iter().map(|u| &u.project).collect();
        crate::machine::Whole::of(c.machine.as_ref().unwrap(), &root, &projects).unwrap()
    }

    /// Ten times the boards on one line were 120 times the text, 72 MB, and no compiler came to an end with it.
    #[test]
    fn the_text_grows_with_the_boards_and_not_with_their_third_power() {
        let [few, many] = ["busbars/four", "busbars"].map(|place| super::super::tables::source(&Plan::of(&machine(place).design)).len());
        assert!(many < 15 * few, "{few} bytes for 6 boards, {many} for 62");
    }

    /// Every solver of six boards on one line, in both forms, with numbers of chance: they agree in every bit.
    #[test]
    fn lists_and_loops_give_what_is_written_out() {
        let whole = machine("busbars/four");
        let plan = Plan::of(&whole.design);

        let dir = std::env::temp_dir().join(format!("nihilo-forms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, written_out) in [("lists", 0), ("plain", usize::MAX)] {
            let text = super::super::tables::source_with(&plan, written_out);
            assert_eq!(text.contains("nh_answer(") && text.contains("nh_take_apart("), name == "lists");
            std::fs::write(dir.join(format!("{name}.c")), format!("#define nh_design {name}\n{text}")).unwrap();
        }
        std::fs::write(dir.join("both.c"), include_str!("../../tests/fake/forms.c")).unwrap();
        let program = dir.join("both");
        let mut clang = std::process::Command::new("clang");
        clang.args(crate::cc::HOST_FLAGS).arg("-I").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/rt"));
        let math = concat!(env!("CARGO_MANIFEST_DIR"), "/rt/nh_math.c");
        let made = clang.args(["both.c", "lists.c", "plain.c", math, "-lm", "-o"]).arg(&program).current_dir(&dir).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let run = std::process::Command::new(&program).output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stdout));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sixty boards on one line, in the small form: what each of them has behind its capacitors is solved by itself, and whenever one of
    /// their controllers wakes six numbers are looked for. All in one were 600, and there every ground met every other one.
    #[test]
    fn a_board_on_a_long_line_wakes_alone() {
        let whole = machine("busbars");
        let plan = Plan::small(&whole.design, false);
        let size = |n: &str| {
            let net = whole.design.net_by_name(n).unwrap();
            let (k, _) = plan.home(net).unwrap();
            (k, plan.clusters[k].nodes.len())
        };
        let (board, few) = size("row2/bar7/VM");
        assert_eq!(size("row2/bar7/VR"), (board, few));
        assert!(few < 10 && size("row2/bar8/VM").0 != board, "{few}");
        let (line, many) = size("row2/bar7/P24");
        assert!(line != board && size("row3/bar20/VP") == (line, many) && many < 300, "{many}");
        assert!(!super::super::tables::source(&plan).contains("nh_take_apart("));
    }
}
