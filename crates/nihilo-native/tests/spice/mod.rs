//! ngspice as referee. The netlist follows the text of `rt/analog.md` and knows
//! nothing of the solver: one behavioural source for each equation, everything in
//! one system.

use crate::script::{Change, Injected, Out};
use nihilo_ir::{Design, Element, ElementKind, Node, PartId, PinDef, PinKind, PinRef};
use nihilo_native::number::{Numbers, all_values};
use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::fmt::Write;
use std::hash::{Hash, Hasher};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Voltages of all nets at the times the referee chose.
pub struct Waves {
    pub times: Vec<f64>,
    /// By net, then by time.
    pub volts: Vec<Vec<f64>>,
}

/// Makes the thermal voltage 25.69 mV.
const CELSIUS: f64 = 24.97;
const VT: f64 = 25.69e-3;
const LEAST_OHMS: f64 = 1e-3;

/// A quantity over time: straight lines between these points.
#[derive(Clone, Debug)]
struct Course(Vec<(f64, f64)>);

impl Course {
    fn constant(v: f64) -> Course {
        Course(vec![(0.0, v)])
    }
    fn last(&self) -> f64 {
        self.0[self.0.len() - 1].1
    }
    fn at(&self, t: f64) -> f64 {
        let after = self.0.iter().position(|p| p.0 > t);
        match after {
            None => self.last(),
            Some(0) => self.0[0].1,
            Some(i) => {
                let (a, b) = (self.0[i - 1], self.0[i]);
                a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
            }
        }
    }
    /// From `t` on it goes to `v`, where it arrives at `until`, but not in less than `edge`.
    fn go(&mut self, t: f64, v: f64, until: f64, edge: f64) {
        let now = self.at(t);
        self.0.retain(|p| p.0 < t);
        self.0.push((t, now));
        self.0.push((until.max(t + edge), v));
    }
}

struct Netlist<'d> {
    design: &'d Design,
    numbers: Numbers,
    params: Vec<Course>,
    /// Conductance of each stage and pull to the high and to the low side, and
    /// the current of each load, 0 to 1 or in amperes.
    pins: BTreeMap<(usize, &'static str), Course>,
    ambient: Course,
    injections: Vec<(u64, u64, usize, Injected)>,
    /// Harness parts on a net are cut off while this is 0.
    present: BTreeMap<usize, Course>,
    style: Style,
    edge: f64,
    text: String,
    count: usize,
}

fn node(n: &str) -> String {
    format!("n{n}")
}

/// Ways of writing the same down. What stops the referee in one may not in another.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// One expression for both sides of a corner.
    Whole,
    /// The same, and it does not try voltages out of all reason at a transistor.
    Gentle,
    /// An expression for each side of a corner.
    Split,
}

/// `ln(1 + exp u)`, for any u.
fn softplus(u: &str, style: Style) -> String {
    match style {
        Style::Split => format!("(({u}) > 0 ? ({u}) + ln(1 + exp(-({u}))) : ln(1 + exp({u})))"),
        _ => format!("(max({u}, 0) + ln(1 + exp(-abs({u}))))"),
    }
}

impl<'d> Netlist<'d> {
    fn new(design: &'d Design, celsius: f64, course: &[(u64, Change)], edge: f64) -> Netlist<'d> {
        let mut n = Netlist {
            design,
            numbers: Numbers::of(design),
            params: all_values(design).into_iter().map(Course::constant).collect(),
            pins: BTreeMap::new(),
            ambient: Course::constant(celsius),
            injections: Vec::new(),
            present: BTreeMap::new(),
            style: Style::Whole,
            edge,
            text: String::new(),
            count: 0,
        };
        for (at, change) in course {
            n.follow(*at, change);
        }
        n
    }

    fn pin_course(&mut self, pin: usize, what: &'static str) -> &mut Course {
        self.pins.entry((pin, what)).or_insert_with(|| Course::constant(0.0))
    }

    fn follow(&mut self, at: u64, change: &Change) {
        let (t, edge) = (at as f64 * 1e-12, self.edge);
        match *change {
            Change::Drive(pin, out) => {
                let drains = self.definition(pin).kind == PinKind::OpenDrain;
                self.pin_course(pin, "drive_h").go(t, (out == Out::High && !drains) as u8 as f64, t, edge);
                self.pin_course(pin, "drive_l").go(t, (out == Out::Low) as u8 as f64, t, edge);
            }
            Change::Pull(pin, out) => {
                self.pin_course(pin, "pull_h").go(t, (out == Out::High) as u8 as f64, t, edge);
                self.pin_course(pin, "pull_l").go(t, (out == Out::Low) as u8 as f64, t, edge);
            }
            Change::Load(pin, amps) => self.pin_course(pin, "load").go(t, amps, t, edge),
            Change::Param { param, value, until, .. } => self.params[param].go(t, value, until, edge),
            Change::Turn { .. } => unimplemented!("circuit/switching.rs compares motors"),
            Change::Ambient { celsius, until } => self.ambient.go(t, celsius, until, edge),
            Change::Inject(net, what) => {
                if let Some(last) = self.injections.iter_mut().rev().find(|i| i.2 == net) {
                    last.1 = last.1.min(at);
                }
                let end = match what {
                    Injected::Discharge { farads, ohms, .. } => at + (20.0 * farads * ohms.max(LEAST_OHMS) * 1e12) as u64,
                    _ => u64::MAX,
                };
                self.injections.push((at, end, net, what));
                if let Injected::Discharge { .. } = what {
                    let c = self.present.entry(net).or_insert_with(|| Course::constant(1.0));
                    c.go(t, 0.0, t, edge);
                    c.go(end as f64 * 1e-12, 1.0, 0.0, edge);
                }
            }
        }
    }

    fn definition(&self, pin: usize) -> &'d PinDef {
        let r = self.place(pin);
        &self.design.def(r.part).pins[r.pin]
    }
    fn place(&self, pin: usize) -> PinRef {
        let part =
            (0..self.design.parts.len()).rfind(|p| self.numbers.first_pin(*p) <= pin && !self.design.parts[*p].pins.is_empty()).unwrap();
        PinRef { part, pin: pin - self.numbers.first_pin(part) }
    }

    fn line(&mut self, text: &str) {
        self.count += 1;
        let _ = writeln!(self.text, "{text}");
    }
    /// A name nobody else has.
    fn name(&mut self, letter: &str) -> String {
        self.count += 1;
        format!("{letter}{}", self.count)
    }
    fn resistor(&mut self, a: &str, b: &str, ohms: f64) {
        let name = self.name("R");
        self.line(&format!("{name} {a} {b} {ohms:e}"));
    }
    fn capacitor(&mut self, a: &str, b: &str, farads: f64) {
        if farads > 0.0 {
            let name = self.name("C");
            self.line(&format!("{name} {a} {b} {farads:e}"));
        }
    }
    /// Current from a to b.
    fn current(&mut self, a: &str, b: &str, amps: &str) {
        let name = self.name("B");
        self.line(&format!("{name} {a} {b} I = {amps}"));
    }
    /// An auxiliary node that has the value of an expression.
    fn value(&mut self, expression: &str) -> String {
        let (name, at) = (self.name("B"), self.name("x"));
        self.line(&format!("{name} {at} 0 V = {expression}"));
        format!("V({at})")
    }
    /// A course as something that can stand in an expression.
    fn over_time(&mut self, c: &Course) -> String {
        if c.0.iter().all(|p| p.1 == c.0[0].1) {
            return format!("{:e}", c.0[0].1);
        }
        let (name, at) = (self.name("V"), self.name("t"));
        let mut list = String::new();
        for (i, (t, v)) in c.0.iter().enumerate() {
            let _ = write!(list, "{}{t:.15e} {v:e}", if i % 4 == 3 { "\n+ " } else { " " });
        }
        self.line(&format!("{name} {at} 0 PWL({list})"));
        format!("V({at})")
    }

    fn net(&self, r: PinRef) -> String {
        let net = self.numbers.net(r);
        if net == self.design.ground { "0".into() } else { node(&net.to_string()) }
    }
    /// Net of the ground that a pin counts from: the one that it names, or the first that is wired, or the first at all.
    fn ground_of(&self, r: PinRef) -> String {
        let def = self.design.def(r.part);
        let grounds = || (0..def.pins.len()).filter(|p| def.pins[*p].kind == PinKind::Ground);
        let named = def.pins[r.pin].against.as_ref().and_then(|own| grounds().find(|p| def.pins[*p].name == *own));
        let wired = grounds().find(|p| self.design.parts[r.part].pins[*p].is_some());
        named.or(wired).or(grounds().next()).map_or("0".into(), |pin| self.net(PinRef { part: r.part, pin }))
    }

    fn write(&mut self) {
        for net in 0..self.numbers.net_count() {
            if net != self.design.ground {
                self.resistor(&node(&net.to_string()), "0", 1e12);
                // A net without a pin has no capacitance, but must keep its voltage.
                if self.design.nets.get(net).is_some_and(|n| n.pins.is_empty()) {
                    self.capacitor(&node(&net.to_string()), "0", 1e-15);
                }
            }
        }
        for part in 0..self.design.parts.len() {
            for element in 0..self.design.parts[part].elements.len() {
                self.element(part, element);
            }
            for pin in 0..self.design.parts[part].pins.len() {
                self.pin(PinRef { part, pin });
            }
        }
        for i in 0..self.injections.len() {
            self.injection(self.injections[i]);
        }
    }

    /// While a spark hits one of these nets a harness part is not there.
    fn presence(&mut self, part: PartId, nets: &[usize]) -> Option<String> {
        if !self.design.def(part).is_virtual() {
            return None;
        }
        let c = nets.iter().find_map(|n| self.present.get(n).cloned())?;
        Some(self.over_time(&c))
    }

    /// The other side of a contact that is closed while a part is there.
    fn contact(&mut self, at: &str, ohms: f64, there: &str) -> String {
        let x = self.name("x");
        self.current(at, &x, &format!("(V({at}) - V({x})) / {ohms:e} * {there}"));
        self.resistor(&x, "0", 1e12);
        x
    }

    fn element(&mut self, part: PartId, index: usize) {
        let e: &Element = &self.design.parts[part].elements[index];
        let mut inner = |n: &Node| match n {
            Node::Pin(pin) => self.net(PinRef { part, pin: *pin }),
            Node::Internal(name) => {
                let at = format!("p{part}_{name}");
                if !self.text.contains(&format!(" {at} 0 1e12")) {
                    self.count += 1;
                    let _ = writeln!(self.text, "R{} {at} 0 1e12", self.count);
                }
                at
            }
        };
        let at: Vec<String> = e.nodes.iter().map(&mut inner).collect();
        let nets: Vec<usize> = e
            .nodes
            .iter()
            .filter_map(|n| if let Node::Pin(pin) = n { Some(self.numbers.net(PinRef { part, pin: *pin })) } else { None })
            .collect();
        let course = |name: &str| self.params[self.numbers.param(self.design, part, &e.name, name).unwrap()].clone();
        let c: BTreeMap<&str, Course> = e.kind.params().iter().map(|(p, _)| (*p, course(p))).collect();
        let first = |name: &str| c[name].0[0].1;
        let presence = self.presence(part, &nets);
        let gate = presence.as_ref().map_or(String::new(), |g| format!(" * {g}"));
        match e.kind {
            ElementKind::Resistor => {
                let (ohms, tc) = (self.over_time(&c["ohms"]), self.over_time(&c["tc"]));
                let t = self.over_time(&self.ambient.clone());
                self.current(
                    &at[0],
                    &at[1],
                    &format!("(V({0}) - V({1})) / max({LEAST_OHMS}, {ohms} * (1 + {tc} * ({t} - 25))){gate}", at[0], at[1]),
                );
            }
            ElementKind::Capacitor => {
                let (farads, esr, half, floor) = (first("farads"), first("esr"), first("v_half"), first("floor"));
                let mut from = at[0].clone();
                if let Some(g) = &presence {
                    from = self.contact(&at[0], esr.max(1e-5), g);
                } else if esr > 0.0 {
                    from = self.name("x");
                    self.resistor(&at[0], &from, esr);
                }
                if half == 0.0 {
                    self.capacitor(&from, &at[1], farads);
                } else {
                    let name = self.name("C");
                    self.line(&format!("{name} {from} {b} Q = '{farads:e} * ({floor:e} * V({from}, {b}) + (1 - {floor:e}) * {half:e} * atan(V({from}, {b}) / {half:e}))'", b = at[1]));
                }
            }
            ElementKind::Inductor if presence.is_some() => {
                // Nobody knows where its energy goes when the connector opens: the current
                // is over at once.
                let (x, g) = (self.name("x"), presence.unwrap());
                let (volts, dcr) = (format!("(V({}) - V({}))", at[0], at[1]), first("dcr").max(1e-9));
                self.capacitor(&x, "0", 1.0);
                self.current("0", &x, &format!("({volts} * {g} - V({x}) * {dcr:e}) / {:e} - (1 - {g}) * V({x}) * 1e12", first("henries")));
                self.current(&at[0], &at[1], &format!("V({x}) * {g}"));
            }
            ElementKind::Inductor => {
                let (x, name) = (self.name("x"), self.name("L"));
                self.line(&format!("{name} {} {x} {:e}", at[0], first("henries")));
                self.resistor(&x, &at[1], first("dcr").max(1e-9));
            }
            ElementKind::Diode => self.diode(&at[0], &at[1], &c, presence.as_deref()),
            ElementKind::Nmos | ElementKind::Pmos | ElementKind::Ldo if presence.is_some() => {
                unimplemented!("{} is no part of a harness that sparks hit", e.kind.name())
            }
            ElementKind::Nmos => self.transistor(&at, &c, 1.0),
            ElementKind::Pmos => self.transistor(&at, &c, -1.0),
            ElementKind::Ldo => self.regulator(&at, &c),
            ElementKind::Switch => {
                let mut g = Course(Vec::new());
                for (t, closed) in &c["closed"].0 {
                    let ohms = if *closed >= 0.5 { first("ron") } else { first("roff") };
                    g.0.push((*t, 1.0 / ohms.max(LEAST_OHMS)));
                }
                let g = self.over_time(&g);
                let limit = first("limit");
                let free = format!("(V({}) - V({})) * {g}{gate}", at[0], at[1]);
                let amps = if limit > 0.0 { format!("min(max({free}, {:e}), {limit:e})", -limit) } else { free };
                self.current(&at[0], &at[1], &amps);
            }
            ElementKind::Supply => {
                let (volts, ohms) = (self.over_time(&c["volts"]), self.over_time(&c["ohms"]));
                self.current(&at[1], &at[0], &format!("({volts} - (V({}) - V({}))) / max({LEAST_OHMS}, {ohms}){gate}", at[0], at[1]));
            }
            ElementKind::Load => {
                let (amps, least) = (self.over_time(&c["amps"]), self.over_time(&c["volts_min"]));
                self.current(&at[0], &at[1], &format!("{amps} * min(max(2 * (V({}) - V({})) / {least} - 1, 0), 1){gate}", at[0], at[1]));
            }
            kind => unimplemented!("{}", kind.name()),
        }
    }

    /// Forward branch of a junction with its series resistance.
    fn junction(&mut self, a: &str, k: &str, is: f64, n: f64, rs: f64) {
        if is <= 0.0 {
            return;
        }
        let (name, model) = (self.name("D"), self.name("dm"));
        // A femtofarad inside helps it to converge.
        self.line(&format!(".model {model} D(IS={is:e} N={n:e} RS={:e} CJO=1e-15 TT=0)", rs.max(LEAST_OHMS)));
        self.line(&format!("{name} {a} {k} {model}"));
    }

    fn diode(&mut self, a: &str, k: &str, c: &BTreeMap<&str, Course>, presence: Option<&str>) {
        let first = |name: &str| c[name].0[0].1;
        let (is, n, mut rs) = (first("is"), first("n"), first("rs"));
        let mut from = a.to_string();
        if let Some(g) = presence {
            from = self.contact(a, rs.max(LEAST_OHMS), g);
            rs = 0.0;
        }
        if self.ambient.0.len() == 1 {
            let warm = is * (-first("tc_v") * (self.ambient.last() - 25.0) / (n * VT)).exp();
            self.junction(&from, k, warm, n, rs);
        } else {
            // The temperature moves, so the junction is written out.
            let (t, x) = (self.over_time(&self.ambient.clone()), self.name("x"));
            self.resistor(&from, &x, rs.max(LEAST_OHMS));
            let nvt = n * VT;
            self.current(
                &x,
                k,
                &format!("{is:e} * exp(-({:e}) * ({t} - 25) / {nvt:e}) * (exp(min(V({x}, {k}) / {nvt:e}, 100)) - 1)", first("tc_v")),
            );
        }
        if first("bv") != 0.0 {
            let u = format!("((-V({a}) + V({k}) - {:e}) / 50e-3)", first("bv"));
            let gate = presence.map_or(String::new(), |g| format!(" * {g}"));
            self.current(k, a, &format!("50e-3 / {:e} * {}{gate}", first("rbv").max(LEAST_OHMS), softplus(&u, self.style)));
        }
        self.capacitor(a, k, first("cj"));
    }

    /// `sign` is -1 for a p-channel, whose voltages and currents are all reversed.
    fn transistor(&mut self, at: &[String], c: &BTreeMap<&str, Course>, sign: f64) {
        let p = |name: &str| c[name].0[0].1;
        let (d, g, s) = (&at[0], &at[1], &at[2]);
        let low = if sign > 0.0 { format!("min(V({d}), V({s}))") } else { format!("(-max(V({d}), V({s})))") };
        let vds = self.value(&format!("abs(V({d}) - V({s}))"));
        let u = self.value(&format!("({sign} * V({g}) - {low} - {:e}) / 78e-3", p("vto")));
        let u = if self.style == Style::Gentle { format!("min({u}, 1e3)") } else { u };
        let vov = self.value(&format!("78e-3 * {}", softplus(&u, self.style)));
        let (kp, lambda) = (p("kp"), p("lambda"));
        let linear = format!("{kp:e} * ({vov} - {vds} / 2) * (1 + {lambda:e} * {vds})");
        let flat = format!("{kp:e} / 2 * {vov} * {vov} * (1 + {lambda:e} * {vds}) / max({vds}, 1e-9)");
        let conductance = self.value(&format!("{vds} < {vov} ? {linear} : {flat}"));
        self.current(d, s, &format!("{conductance} * (V({d}) - V({s})) / (1 + {:e} * {conductance})", p("rds")));
        self.capacitor(g, s, p("cgs"));
        self.capacitor(g, d, p("cgd"));
        self.capacitor(d, s, p("cds"));
        let (anode, cathode) = if sign > 0.0 { (s, d) } else { (d, s) };
        self.junction(anode, cathode, p("body_is"), p("body_n"), p("body_rs"));
    }

    fn regulator(&mut self, at: &[String], c: &BTreeMap<&str, Course>) {
        let p = |name: &str| c[name].0[0].1;
        let (vin, vout) = (format!("(V({}) - V({}))", at[0], at[2]), format!("(V({}) - V({}))", at[1], at[2]));
        let ramp = {
            // A switch with hysteresis finds out whether it is enabled.
            let (on, ramp, one) = (self.name("x"), self.name("x"), self.name("x"));
            let (source, switch, model) = (self.name("V"), self.name("S"), self.name("sm"));
            let (en, by) = if p("en_volts") > 0.0 { (p("en_volts"), &at[3]) } else { (1.0, &at[0]) };
            self.line(&format!("{source} {one} 0 1"));
            self.line(&format!(".model {model} SW(VT={:e} VH={:e} RON=1 ROFF=1e9)", 0.95 * en, 0.05 * en));
            self.line(&format!("{switch} {one} {on} {by} {} {model} OFF", at[2]));
            self.resistor(&on, "0", 1e3);
            if p("soft_start") > 0.0 {
                let speed = 1.0 / p("soft_start");
                self.capacitor(&ramp, "0", 1.0);
                self.current("0", &ramp, &format!("V({on}) > 0.5 ? (V({ramp}) < 1 ? {speed:e} : 0) : -V({ramp}) * 1e10"));
                format!("(V({on}) > 0.5 ? min(max(V({ramp}), 0), 1) : 0)")
            } else {
                format!("(V({on}) > 0.5 ? 1 : 0)")
            }
        };
        let volts = p("volts");
        let target = format!("{ramp} * ({volts:e} + {:e} * ({vin} - {volts:e}))", p("line"));
        let most = match p("short") {
            0.0 => format!("{:e}", p("limit")),
            short => format!("({short:e} + {:e} * min(max({vout} / {volts:e}, 0), 1))", p("limit") - short),
        };
        let rises = format!("(({target}) - {vout}) / {:e}", p("out_ohms").max(LEAST_OHMS));
        let drops = format!("({vin} - {:e} - {vout}) / {:e}", p("dropout_volts"), p("dropout_ohms").max(LEAST_OHMS));
        let wakes = (0.9 * if p("en_volts") > 0.0 { p("en_volts") } else { 1.0 }).clamp(0.55, 1.0);
        let faint = format!("{:e} * ({vin} - 0.5)", p("limit") / (wakes - 0.5));
        let most = if p("iq") > 0.0 { format!("min({most}, {faint})") } else { most };
        let io = self.value(&format!("max(0, min(min({rises}, {drops}), {most}))"));
        self.current(&at[0], &at[1], &io);
        self.current(&at[0], &at[2], &format!("{:e} * min(max(2 * {vin} - 1, 0), 1)", p("iq")));
    }

    fn pin(&mut self, r: PinRef) {
        let def = self.design.def(r.part);
        let q = &def.pins[r.pin];
        let (net, number) = (self.net(r), self.numbers.pin(r));
        let cell = q.kind.is_digital() || q.kind == PinKind::Analog;
        let ground = self.ground_of(r);
        if self.pins.contains_key(&(number, "load")) {
            let amps = self.over_time(&self.pins[&(number, "load")].clone());
            self.current(&net, &ground, &format!("{amps} * min(max(2 * (V({net}) - V({ground})) - 1, 0), 1)"));
        }
        let own = q.farads.unwrap_or(if cell { 5e-12 } else { 0.0 });
        let trace = if self.design.parts[r.part].pins[r.pin].is_some() { 2e-12 } else { 0.0 };
        let presence = self.presence(r.part, &[self.numbers.net(r)]);
        if net != "0" {
            let at = presence.as_ref().map_or(net.clone(), |g| self.contact(&net, 0.1, g));
            self.capacitor(&at, "0", own + trace);
        }
        if !cell || net == "0" {
            return;
        }
        let gate = presence.map_or(String::new(), |g| format!(" * {g}"));
        let supply = q.supply.as_deref().and_then(|s| def.pin(s));
        let high = match supply {
            Some(pin) => format!("V({})", self.net(PinRef { part: r.part, pin })),
            None => format!("{:e}", self.design.parts[r.part].params.get("volts").map_or(3.3, |v| v.value)),
        };
        let taken = supply.map(|pin| self.net(PinRef { part: r.part, pin }));
        let (stage, pull) = (q.drive_ohms.unwrap_or(40.0).max(LEAST_OHMS), q.pull_ohms.unwrap_or(45e3).max(LEAST_OHMS));
        for (what, far, ohms) in [("drive_h", true, stage), ("drive_l", false, stage), ("pull_h", true, pull), ("pull_l", false, pull)] {
            let Some(c) = self.pins.get(&(number, what)).cloned() else { continue };
            let on = self.over_time(&c);
            let (level, from) =
                if far { (high.clone(), taken.clone().unwrap_or("0".into())) } else { (format!("V({ground})"), ground.clone()) };
            self.current(&from, &net, &format!("({level} - V({net})) / {ohms:e} * {on}{gate}"));
        }
        // A gate keeps its charge, whatever its datasheet promises at most.
        let mos = |e: &&Element| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos);
        let gate_of_one = self.design.parts[r.part].elements.iter().filter(mos).any(|e| e.nodes[1] == Node::Pin(r.pin));
        if let (true, Some(leak), false) = (q.kind.is_digital(), q.leakage_amps, gate_of_one) {
            let nominal = supply.and_then(|pin| self.design.parts[r.part].pins[pin]).and_then(|n| self.design.nets[n].volts);
            self.resistor(&net, "0", nominal.filter(|v| *v > 0.0).unwrap_or(3.3) / leak);
        }
        if def.is_virtual() || q.absolute.is_some_and(|a| a.min < -1.0) {
            return;
        }
        self.current(&ground, &net, &format!("max(0, V({ground}) - 0.65 - V({net})) / 2"));
        let to_supply = q.absolute_over_supply.map_or(q.supply.is_some() && q.absolute.is_none(), |over| over <= 1.0);
        match (to_supply, taken, q.absolute) {
            (true, Some(rail), _) => self.current(&net, &rail, &format!("max(0, V({net}) - V({rail}) - 0.65) / 2")),
            (_, _, Some(a)) => self.current(&net, &ground, &format!("max(0, V({net}) - V({ground}) - {:e}) / 2", a.max + 3.0)),
            _ => {}
        }
    }

    fn injection(&mut self, (from, to, net, what): (u64, u64, usize, Injected)) {
        let (at, edge) = (node(&net.to_string()), self.edge);
        let mut on = Course::constant((from == 0) as u8 as f64);
        if from > 0 {
            on.go(from as f64 * 1e-12, 1.0, 0.0, edge);
        }
        if to < u64::MAX {
            on.go(to as f64 * 1e-12, 0.0, 0.0, edge);
        }
        let on = self.over_time(&on);
        let start = from as f64 * 1e-12;
        match what {
            Injected::None => {}
            Injected::Source { volts, ohms } => {
                self.current("0", &at, &format!("({volts:e} - V({at})) / {:e} * {on}", ohms.max(LEAST_OHMS)));
            }
            Injected::Sine { volts, amplitude, hertz, ohms } => {
                let wave = format!("{volts:e} + {amplitude:e} * sin(6.283185307179586 * {hertz:e} * max(0, time - {start:.15e}))");
                self.current("0", &at, &format!("({wave} - V({at})) / {:e} * {on}", ohms.max(LEAST_OHMS)));
            }
            Injected::Discharge { volts, farads, ohms } => {
                let (name, x) = (self.name("C"), self.name("x"));
                self.line(&format!("{name} {x} 0 {farads:e} IC={volts:e}"));
                self.current(&x, &at, &format!("(V({x}) - V({at})) / {:e} * {on}", ohms.max(LEAST_OHMS)));
            }
        }
    }
}

/// What the referee says about itself; `None` when it is not installed.
fn version() -> Option<&'static str> {
    static SAID: OnceLock<Option<String>> = OnceLock::new();
    let ask = || {
        let out = Command::new("ngspice").arg("--version").output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    SAID.get_or_init(ask).as_deref()
}
pub fn is_there() -> bool {
    version().is_some()
}

/// What the referee is told.
pub struct Trial<'d> {
    pub design: &'d Design,
    pub celsius: f64,
    /// Everything that changes, in order.
    pub course: Vec<(u64, Change)>,
    pub seconds: f64,
    /// Longest step.
    pub step: f64,
    pub reltol: f64,
    /// How long a switch takes, s. The circuit itself switches at once.
    pub edge: f64,
}

/// Processor time for an answer, s. The clock on the wall says little on a busy machine.
const PATIENCE: u32 = 60;
const TOO_LONG: &str = "it takes too long";

/// Methods of integration and tolerances, as multiples of the one asked for.
const WAYS: [(&str, f64); 6] = [("gear", 1.0), ("trap", 1.0), ("gear", 0.2), ("gear", 3.0), ("trap", 3.0), ("gear", 10.0)];

/// Runs the referee. When it does not get to the end it tries again in another
/// way, unless it was too slow. The error is what it said last.
pub fn judge(trial: &Trial, dir: &Path) -> Result<Waves, String> {
    let mut last = String::new();
    for style in [Style::Whole, Style::Gentle, Style::Split] {
        for (method, share) in WAYS {
            match judge_by(trial, dir, method, share * trial.reltol, style) {
                Err(e) if e != TOO_LONG => last = e,
                other => return other,
            }
        }
    }
    Err(last)
}

fn netlist(trial: &Trial, shown: &[usize], method: &str, reltol: f64, style: Style) -> String {
    let mut n = Netlist::new(trial.design, trial.celsius, &trial.course, trial.edge);
    n.style = style;
    n.write();
    let mut text = format!("nihilo\n{}", n.text);
    let _ = writeln!(text, ".options reltol={reltol:e} vntol=1e-6 abstol=1e-11 chgtol=1e-17 trtol=1 gmin=1e-15");
    let _ = writeln!(text, ".options method={method} maxord=2 itl4=200 temp={CELSIUS} tnom={CELSIUS}");
    let _ = writeln!(text, ".control\nset wr_singlescale\nset numdgt=12\nset filetype=ascii");
    // Its first step is a tenth of the first number.
    let first = if style == Style::Gentle { "1e-14" } else { "1e-11" };
    let _ = writeln!(text, "tran {first} {:e} 0 {:e} uic", trial.seconds, trial.step);
    let list: Vec<String> = shown.iter().map(|i| format!("v({})", node(&i.to_string()))).collect();
    let _ = writeln!(text, "wrdata out.txt {}\nquit\n.endc\n.end", list.join(" "));
    text
}

/// What it says goes to the file `words`, when it comes to an end.
fn run(dir: &Path, words: &Path) -> Result<(), String> {
    let draft = dir.join("saying.txt");
    let file = std::fs::File::create(&draft).unwrap();
    let status = Command::new("sh")
        .args(["-c", &format!("ulimit -t {PATIENCE} && exec ngspice -b circuit.cir")])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .status()
        .unwrap();
    const KILL: i32 = 9;
    if status.signal() == Some(KILL) {
        return Err(TOO_LONG.into());
    }
    std::fs::rename(draft, words).unwrap();
    Ok(())
}

fn judge_by(trial: &Trial, dir: &Path, method: &str, reltol: f64, style: Style) -> Result<Waves, String> {
    let nets = Numbers::of(trial.design).net_count();
    let shown: Vec<usize> = (0..nets).filter(|i| *i != trial.design.ground).collect();
    let text = netlist(trial, &shown, method, reltol, style);
    // The same question has the same answer.
    let mut key = DefaultHasher::new();
    (version(), &text).hash(&mut key);
    let dir = dir.join(format!("{:016x}", key.finish()));
    let (answer, words) = (dir.join("out.txt"), dir.join("said.txt"));
    if !words.exists() {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("circuit.cir"), text).unwrap();
        run(&dir, &words)?;
    }
    let said = String::from_utf8_lossy(&std::fs::read(&words).unwrap()).into_owned();
    let complaint = || said.lines().filter(|l| !l.trim().is_empty()).rev().take(6).collect::<Vec<_>>().join(" | ");
    let Ok(table) = std::fs::read_to_string(answer) else { return Err(complaint()) };
    // It does not show where it starts from: everything is empty.
    let mut waves = Waves { times: vec![0.0], volts: vec![vec![0.0]; nets] };
    for line in table.lines() {
        let v: Vec<f64> = line.split_whitespace().map(|w| w.parse().unwrap()).collect();
        waves.times.push(v[0]);
        for (i, net) in shown.iter().enumerate() {
            waves.volts[*net].push(v[i + 1]);
        }
    }
    waves.volts[trial.design.ground] = vec![0.0; waves.times.len()];
    match waves.times.last() {
        Some(t) if *t >= trial.seconds * 0.999999 => Ok(waves),
        t => Err(format!("stopped at {t:?}: {}", complaint())),
    }
}
