//! Which faults a device can have, and what each is to its circuit.

use nihilo_geom::{Shape, place};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Two things that touch, ohm. The same as in the mistakes of an assembly line.
pub const TOUCH_OHMS: f64 = 0.05;
/// Solder and splinters of metal bridge so much bare board between two pads, mm.
const REACH_MM: f64 = 1.4;
/// A torn resistor has so many times its value, and at least so much, ohm: a gate behind it keeps its
/// charge for many minutes, as behind a joint that is broken. Through 1 Gohm it would be empty after two seconds.
const TORN: f64 = 1e3;
const TORN_OHMS: f64 = 1e12;
/// Regulators whose output is off by a tenth. An estimate.
const DRIFT: f64 = 0.1;
/// Of so many wires that belong to one thing any two may touch.
const FEW_WIRES: usize = 4;
/// The share of its range by which a sensor is wrong that no story moves.
const ASTRAY: f64 = 0.1;

/// What a controller or another chip does once it is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chip {
    /// As without supply, whatever comes in through its signals.
    Off,
    /// The program stands, no interrupts; timers and its watchdog go on.
    Hangs,
    /// Nothing goes on, and every pin keeps its level.
    StandsStill,
    /// Reset for 1 ms every 50 ms.
    Restarts,
    /// Half the clock, and twice.
    Slow,
    Fast,
}

/// What an open pin that listens hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ground,
    /// The voltage of this net.
    Supply(NetId),
    /// The highest voltage that its net ever had.
    Highest,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Param {
        part: PartId,
        element: String,
        param: &'static str,
        value: f64,
    },
    /// The pin comes off its net, and what is plugged into it with it.
    Cut(PinRef),
    Hang(PinRef, Level),
    /// Always the lower number first.
    Join(NetId, NetId),
    /// A stimulus stays at a value, or at what it is.
    Held {
        part: PartId,
        stimulus: String,
        value: Option<f64>,
    },
    Chip(PartId, Chip),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    /// `q always-on`, `mat.P1 to mat.P2`
    pub name: String,
    pub part: PartId,
    /// Named where a part has several.
    pub element: Option<String>,
    pub mode: String,
    pub share: Option<f64>,
    pub source: String,
    /// Each is a circuit of its own, and the worst of them counts.
    pub ways: Vec<Vec<Effect>>,
}

/// Faults that come to the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    /// The first of the names in the alphabet comes first.
    pub faults: Vec<usize>,
    pub ways: Vec<Vec<Effect>>,
}

struct Maker<'a> {
    d: &'a Design,
    out: Vec<Fault>,
}

/// Every single fault, by its name.
pub fn faults(d: &Design) -> Vec<Fault> {
    let mut m = Maker { d, out: Vec::new() };
    for (part, p) in d.parts.iter().enumerate() {
        let def = d.def(part);
        if def.class == PartClass::TestPoint {
            continue;
        }
        m.elements(part);
        m.stuck(part);
        let on_net: Vec<usize> = (0..p.pins.len()).filter(|i| p.pins[*i].is_some()).collect();
        // A shaft is no contact that opens, and touching it with a wire does nothing.
        let wired: Vec<usize> = on_net.iter().copied().filter(|i| p.pins[*i].is_some_and(|n| !d.is_shaft(n))).collect();
        if def.is_virtual() {
            m.wires(part, &wired);
            continue;
        }
        if matches!(def.class, PartClass::Connector | PartClass::Cable) {
            m.contacts(part, &wired);
            m.cables(part, &wired);
        } else if on_net.len() > 3 || p.elements.is_empty() {
            m.pins(part, &wired);
        }
        m.gates(part);
        // Of two pads with an element between them that is the `short` of the element.
        if !def.off_board && (def.pins.len() > 2 || p.elements.is_empty()) {
            m.beside(part);
        }
        match def.class {
            PartClass::Mcu => m.controller(part),
            PartClass::Sensor => m.sensor(part),
            _ => {}
        }
    }
    let mut out = m.out;
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

impl Maker<'_> {
    fn add(&mut self, part: PartId, name: String, mode: impl Into<String>, ways: Vec<Vec<Effect>>) {
        self.out.push(Fault { name, part, element: None, mode: mode.into(), share: None, source: String::new(), ways });
    }

    fn net(&self, part: PartId, n: &Node) -> Option<NetId> {
        match n {
            Node::Pin(pin) => self.d.parts[part].pins[*pin],
            Node::Internal(_) => None,
        }
    }

    fn join(&self, part: PartId, e: &Element, ends: &[(usize, usize)]) -> Option<Vec<Effect>> {
        let pair = |(a, b): &(usize, usize)| join(self.net(part, e.nodes.get(*a)?)?, self.net(part, e.nodes.get(*b)?)?);
        ends.iter().map(pair).collect()
    }

    fn elements(&mut self, part: PartId) {
        let (d, p) = (self.d, &self.d.parts[part]);
        let def = d.def(part);
        for e in p.elements.iter().filter(|e| !e.is_left_out()) {
            let stated: Vec<&WayToFail> = def.fails.iter().filter(|f| f.of == e.name).collect();
            let modes: Vec<(FailureMode, Option<f64>, &str)> = if !stated.is_empty() {
                stated.iter().map(|f| (f.mode, f.share, f.source.as_str())).collect()
            } else if def.is_virtual() {
                continue;
            } else {
                FailureMode::of(e.kind).iter().map(|m| (*m, None, "")).collect()
            };
            for (mode, share, source) in modes {
                let Some(way) = self.broken(part, e, mode) else { continue };
                let alone = p.elements.len() == 1;
                let of = if alone { p.path.clone() } else { format!("{}.{}", p.path, e.name) };
                self.out.push(Fault {
                    name: format!("{of} {}", mode.name()),
                    part,
                    element: (!alone).then(|| e.name.clone()),
                    mode: mode.name().into(),
                    share,
                    source: source.into(),
                    ways: vec![way],
                });
            }
        }
    }

    /// `None` where it changes nothing, or where nobody can reach the point inside of a part.
    fn broken(&self, part: PartId, e: &Element, mode: FailureMode) -> Option<Vec<Effect>> {
        use ElementKind::*;
        let set = |param: &'static str, value: f64| Effect::Param { part, element: e.name.clone(), param, value };
        let times = |param: &'static str, by: f64| (!e.bind.contains_key(param)).then(|| set(param, e.params[param] * by));
        let first = || match e.nodes.first()? {
            Node::Pin(pin) => Some(vec![Effect::Cut(PinRef { part, pin: *pin })]),
            Node::Internal(_) => None,
        };
        let inside = |ends: [usize; 2]| ends.iter().any(|n| matches!(e.nodes.get(*n), Some(Node::Internal(_))));
        let effects = match (mode, e.kind) {
            // No switch leads to a point inside of a part, but the element itself can conduct like one.
            (FailureMode::Short, Resistor) if inside([0, 1]) => Some(vec![set("ohms", TOUCH_OHMS)]),
            (FailureMode::Short, Inductor) if inside([0, 1]) => Some(vec![set("henries", 1e-12), set("dcr", TOUCH_OHMS)]),
            (FailureMode::Through, Ldo) if inside([0, 1]) => Some(vec![
                set("volts", 1e3),
                set("dropout_volts", 0.0),
                set("dropout_ohms", TOUCH_OHMS),
                set("limit", 1e6),
                set("short", 0.0),
            ]),
            (FailureMode::Open, Resistor) => Some(vec![set("ohms", (e.params["ohms"] * TORN).max(TORN_OHMS))]),
            (FailureMode::Open, Capacitor) => Some(vec![set("farads", 1e-15)]),
            (FailureMode::Open, Inductor) => Some(vec![set("dcr", TORN_OHMS)]),
            (FailureMode::Open, Battery | Dcmotor) => Some(vec![set("ohms", TORN_OHMS)]),
            (FailureMode::Open, Diode) => Some(vec![set("is", 1e-300), set("bv", 0.0)]),
            (FailureMode::Open, Nmos | Pmos) => Some(vec![set("kp", 1e-12), set("body_is", 1e-300)]),
            (FailureMode::Open, Npn | Pnp) => Some(vec![set("is", 1e-300)]),
            (FailureMode::AlwaysOn, Nmos | Pmos) => Some(vec![set("vto", -20.0)]),
            (FailureMode::AlwaysOn, Npn | Pnp) => self.join(part, e, &[(0, 2)]),
            (FailureMode::Through, Nmos | Pmos | Npn | Pnp) => self.join(part, e, &[(0, 2), (1, 2)]),
            (FailureMode::Through, Ldo) => self.join(part, e, &[(0, 1)]),
            (FailureMode::Short, _) => self.join(part, e, &[(0, 1)]),
            (FailureMode::Half, _) => Some(vec![times("ohms", 0.5)?]),
            (FailureMode::Double, _) => Some(vec![times("ohms", 2.0)?]),
            (FailureMode::Off, _) => Some(vec![set("volts", 0.0)]),
            (FailureMode::Low, _) => Some(vec![times("volts", 1.0 - DRIFT)?]),
            (FailureMode::High, _) => Some(vec![times("volts", 1.0 + DRIFT)?]),
            // Whoever closes it, a stimulus or a model, goes on to do so in vain.
            (FailureMode::StaysOpen, _) => Some(vec![set("ron", e.params["roff"])]),
            (FailureMode::StaysClosed, _) => Some(vec![set("roff", e.params["ron"].max(1e-6))]),
            _ => None,
        };
        // A value that a stimulus moves is not to be had: there a wire breaks instead.
        let moved = |x: &Effect| matches!(x, Effect::Param { param, .. } if e.bind.contains_key(*param));
        if mode == FailureMode::Open && effects.iter().flatten().any(moved) { first() } else { effects }
    }

    fn stuck(&mut self, part: PartId) {
        let (d, path) = (self.d, &self.d.parts[part].path);
        for f in &d.def(part).fails {
            let FailureMode::StuckAt(value) = f.mode else { continue };
            let Some(s) = d.def(part).stimuli.iter().find(|s| s.name == f.of) else { continue };
            let mode = format!("{} at {}", f.of, Quantity::new(value, s.default.unit));
            self.out.push(Fault {
                name: format!("{path} {mode}"),
                part,
                element: None,
                mode,
                share: f.share,
                source: f.source.clone(),
                ways: vec![vec![Effect::Held { part, stimulus: f.of.clone(), value: Some(value) }]],
            });
        }
    }

    fn contacts(&mut self, part: PartId, wired: &[usize]) {
        for &pin in wired {
            let r = PinRef { part, pin };
            self.add(part, format!("{} open", self.d.pin_path(r)), "open", vec![vec![Effect::Cut(r)]]);
        }
        let all = wired.iter().map(|&pin| Effect::Cut(PinRef { part, pin })).collect();
        self.add(part, format!("{} unplugged", self.d.parts[part].path), "unplugged", vec![all]);
    }

    /// Wires of one thing outside, such as a button, that touch: it is no matter how far apart the contacts are at which
    /// they arrive.
    fn cables(&mut self, part: PartId, wired: &[usize]) {
        let d = self.d;
        let net = |pin: usize| d.parts[part].pins[pin];
        for outside in d.parts.iter().enumerate().filter(|(id, _)| !d.def(*id).on_board() && !feeds(d, *id)).map(|(_, p)| p) {
            let shared: Vec<usize> = wired.iter().copied().filter(|pin| outside.pins.contains(&net(*pin))).collect();
            for (a, b) in touching(&shared) {
                self.pair(part, a, b);
            }
        }
    }

    /// The same where no connector has both wires, and a wire that is broken where there is no contact to open.
    fn wires(&mut self, part: PartId, wired: &[usize]) {
        let d = self.d;
        if feeds(d, part) {
            return;
        }
        let plugs = |net: NetId| -> BTreeSet<PartId> {
            let on = d.pins_on(net).map(|(r, _)| r.part);
            on.filter(|p| matches!(d.def(*p).class, PartClass::Connector | PartClass::Cable)).collect()
        };
        let net = |pin: &usize| d.parts[part].pins[*pin];
        let on_board = |net: NetId| d.pins_on(net).any(|(r, _)| d.def(r.part).on_board());
        let ends: Vec<usize> = wired.iter().copied().filter(|pin| net(pin).is_some_and(on_board)).collect();
        for pin in &ends {
            if net(pin).is_some_and(|n| plugs(n).is_empty()) {
                let r = PinRef { part, pin: *pin };
                self.add(part, format!("{} open", d.pin_path(r)), "open", vec![vec![Effect::Cut(r)]]);
            }
        }
        for (a, b) in touching(&ends) {
            if net(&a).zip(net(&b)).is_some_and(|(a, b)| plugs(a).is_disjoint(&plugs(b))) {
                self.pair(part, a, b);
            }
        }
    }

    fn pair(&mut self, part: PartId, a: usize, b: usize) {
        let d = self.d;
        let nets = &d.parts[part].pins;
        let wires = nets[a].zip(nets[b]).filter(|(a, b)| !d.is_shaft(*a) && !d.is_shaft(*b));
        let Some(j) = wires.and_then(|(a, b)| join(a, b)) else { return };
        let [a, b] = [a, b].map(|pin| d.pin_path(PinRef { part, pin }));
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        self.add(part, format!("{a} to {b}"), format!("to {b}"), vec![vec![j]]);
    }

    fn pins(&mut self, part: PartId, wired: &[usize]) {
        let (d, ground) = (self.d, self.d.ground);
        let supply = wired.iter().find(|p| d.def(part).pins[**p].kind == PinKind::PowerIn).and_then(|p| d.parts[part].pins[*p]);
        for &pin in wired {
            let r = PinRef { part, pin };
            let (Some(net), kind, name) = (d.parts[part].pins[pin], d.def(part).pins[pin].kind, d.pin_path(r)) else { continue };
            if d.nets[net].pins.len() > 1 {
                let feeds = is_supply(kind) && d.def(part).behavior.is_some();
                let ways = if feeds {
                    // Else its signals would feed it through the protection of their pins.
                    vec![vec![Effect::Cut(r), Effect::Chip(part, Chip::Off)]]
                } else if self.listens(r) {
                    let high = d.supply_net(r).or(supply).map_or(Level::Highest, Level::Supply);
                    [Level::Ground, high].map(|l| vec![Effect::Cut(r), Effect::Hang(r, l)]).into()
                } else {
                    vec![vec![Effect::Cut(r)]]
                };
                self.add(part, format!("{name} open"), "open", ways);
            }
            if is_supply(kind) || net == ground {
                continue;
            }
            let own = d.supply_net(r).or(supply);
            for to in [Some(ground), own].into_iter().flatten() {
                if let Some(j) = join(net, to) {
                    let mode = format!("to {}", d.nets[to].name);
                    self.add(part, format!("{name} {mode}"), mode, vec![vec![j]]);
                }
            }
        }
    }

    /// A pin that takes something in. That of a controller does what the program made of it.
    fn listens(&self, r: PinRef) -> bool {
        if !self.d.is_mcu(r.part) {
            return matches!(self.d.def(r.part).pins[r.pin].kind, PinKind::Input | PinKind::Bidir | PinKind::Analog);
        }
        let uses = self.d.functions.iter().filter(|f| f.part == r.part);
        let mut roles = uses.flat_map(|f| f.pins.iter().map(move |(role, pin)| (f.interface, role, *pin)));
        roles.any(|(i, role, pin)| pin == r.pin && i != Interface::Dac && i.flow(role).is_some_and(|f| f != Flow::Drives))
    }

    fn gates(&mut self, part: PartId) {
        let d = self.d;
        for e in &d.parts[part].elements {
            if !matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos | ElementKind::Npn | ElementKind::Pnp) {
                continue;
            }
            let Some(Node::Pin(pin)) = e.nodes.get(1) else { continue };
            let r = PinRef { part, pin: *pin };
            if d.parts[part].pins[*pin].is_some() && !d.def(part).is_virtual() {
                let ways = [Level::Ground, Level::Highest].map(|l| vec![Effect::Cut(r), Effect::Hang(r, l)]);
                self.add(part, format!("{} open", d.pin_path(r)), "open", ways.into());
            }
        }
    }

    fn beside(&mut self, part: PartId) {
        for (a, b) in side_by_side(self.d, part) {
            self.pair(part, a, b);
        }
    }

    fn controller(&mut self, part: PartId) {
        use Chip::*;
        for (mode, how) in [("hangs", Hangs), ("stands-still", StandsStill), ("restarts", Restarts), ("slow", Slow), ("fast", Fast)] {
            self.add(part, format!("{} {mode}", self.d.parts[part].path), mode, vec![vec![Effect::Chip(part, how)]]);
        }
    }

    fn sensor(&mut self, part: PartId) {
        let (d, path) = (self.d, &self.d.parts[part].path);
        let def = d.def(part);
        if def.behavior.is_some() {
            self.add(part, format!("{path} silent"), "silent", vec![vec![Effect::Chip(part, Chip::Off)]]);
        }
        let held = |stimulus: &str, value| Effect::Held { part, stimulus: stimulus.into(), value };
        if !def.stimuli.is_empty() {
            self.add(part, format!("{path} keeps"), "keeps", vec![def.stimuli.iter().map(|s| held(&s.name, None)).collect()]);
        }
        for s in &def.stimuli {
            let of = if def.stimuli.len() == 1 { path.clone() } else { format!("{path}.{}", s.name) };
            let (low, high) = astray(d, part, s);
            for (mode, value) in [("low", low), ("high", high)] {
                self.add(part, format!("{of} {mode}"), mode, vec![vec![held(&s.name, Some(value))]]);
            }
        }
    }
}

/// The least and the most that the stories make of a stimulus, or a tenth of its range to
/// either side of what it always is.
fn astray(d: &Design, part: PartId, s: &StimulusDef) -> (f64, f64) {
    let steps = d.scenarios.iter().flat_map(|x| &x.steps);
    let set = steps.filter_map(|x| match &x.action {
        Action::Set { part: p, stimulus, value, .. } | Action::Pulse { part: p, stimulus, value, .. } => {
            (*p == part && *stimulus == s.name).then_some(*value)
        }
        _ => None,
    });
    let (low, high) = set.fold((s.default.value, s.default.value), |(a, b), v| (a.min(v), b.max(v)));
    if low < high {
        return (low, high);
    }
    let range = s.range.unwrap_or(Range::new(low, high));
    let off = ASTRAY * (range.max - range.min);
    if off.is_finite() { ((low - off).max(range.min), (high + off).min(range.max)) } else { (low, high) }
}

/// Any two of a few wires, and neighbours among many.
fn touching(pins: &[usize]) -> Vec<(usize, usize)> {
    let far = if pins.len() <= FEW_WIRES { FEW_WIRES } else { 1 };
    pins.iter().enumerate().flat_map(|(i, a)| pins[i + 1..].iter().take(far).map(|b| (*a, *b))).collect()
}

/// A source of the harness: that it fails is no fault of the device, and a short across it is no more.
fn feeds(d: &Design, part: PartId) -> bool {
    d.def(part).is_virtual() && d.def(part).pins.iter().any(|p| p.kind == PinKind::PowerOut)
}

fn is_supply(kind: PinKind) -> bool {
    matches!(kind, PinKind::PowerIn | PinKind::PowerOut | PinKind::Ground)
}

fn join(a: NetId, b: NetId) -> Option<Effect> {
    (a != b).then(|| Effect::Join(a.min(b), a.max(b)))
}

/// Pins of a part whose pads have nothing between them that solder could not bridge, too: no
/// third pad is closer to both than they are to each other.
fn side_by_side(d: &Design, part: PartId) -> BTreeSet<(usize, usize)> {
    let at = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    let copper = d.footprint(part).pads.iter().filter(|p| p.kind != PadKind::Npth);
    let lands: Vec<(usize, Shape)> = copper.filter_map(|p| Some((d.pad_pin(part, p)?.pin, place::pad(&at, p)))).collect();
    let gap = |a: usize, b: usize| lands[a].1.distance(&lands[b].1);
    let mut out = BTreeSet::new();
    for a in 0..lands.len() {
        for b in a + 1..lands.len() {
            let (g, pins) = (gap(a, b), (lands[a].0, lands[b].0));
            let between = |k: usize| k != a && k != b && gap(a, k) < g && gap(b, k) < g;
            if g <= REACH_MM && pins.0 != pins.1 && !(0..lands.len()).any(between) {
                out.insert((pins.0.min(pins.1), pins.0.max(pins.1)));
            }
        }
    }
    out
}

/// What a circuit is made of, so that equal ones are found. A resistor of the ohms of two things
/// that touch is its two nets joined.
fn key(d: &Design, ways: &[Vec<Effect>]) -> String {
    let ends = |part: PartId, element: &str| {
        let e = d.parts[part].elements.iter().find(|e| e.name == element)?;
        let net = |n: &Node| if let Node::Pin(pin) = n { d.parts[part].pins[*pin] } else { None };
        join(net(&e.nodes[0])?, net(&e.nodes[1])?)
    };
    let same = |e: &Effect| match e {
        Effect::Param { part, element, param: "ohms", value } if *value <= TOUCH_OHMS => ends(*part, element),
        _ => None,
    };
    let one = |way: &Vec<Effect>| {
        let mut all: Vec<String> = way.iter().map(|e| format!("{:?}", same(e).as_ref().unwrap_or(e))).collect();
        all.sort();
        all.dedup();
        all.join(" ")
    };
    ways.iter().map(one).collect::<Vec<_>>().join(" / ")
}

/// Equal circuits once, in the order of their first names.
pub fn cases(d: &Design, faults: &[Fault]) -> Vec<Case> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out: Vec<Case> = Vec::new();
    for (i, f) in faults.iter().enumerate() {
        match seen.get(&key(d, &f.ways)) {
            Some(at) => out[*at].faults.push(i),
            None => {
                seen.insert(key(d, &f.ways), out.len());
                out.push(Case { faults: vec![i], ways: f.ways.clone() });
            }
        }
    }
    out
}

/// What `safety` says cannot happen here, by the number of the fault. A name that is none is an error.
pub fn excluded<'a>(s: &'a Safety, d: &Design, faults: &[Fault]) -> Result<BTreeMap<usize, &'a Exclusion>, Diags> {
    let (mut out, mut wrong) = (BTreeMap::new(), Diags::default());
    for x in &s.exclude {
        match named(d, faults, &x.fault) {
            Ok(found) => out.extend(found.into_iter().map(|f| (f, x))),
            Err(e) => wrong.push(e.at_opt(x.origin.as_ref())),
        }
    }
    if wrong.has_errors() { Err(wrong) } else { Ok(out) }
}

/// Those that a name means: one fault, or all of a part.
pub fn named(d: &Design, faults: &[Fault], wanted: &str) -> Result<Vec<usize>, Diag> {
    let one = |i: &usize| {
        let f = &faults[*i];
        f.name == wanted || turned(&f.name).is_some_and(|t| t == wanted)
    };
    let all: Vec<usize> = (0..faults.len()).filter(one).collect();
    if !all.is_empty() {
        return Ok(all);
    }
    if let Some(part) = d.part_by_path(wanted) {
        let all: Vec<usize> = (0..faults.len()).filter(|i| faults[*i].part == part).collect();
        if !all.is_empty() {
            return Ok(all);
        }
        return Err(Diag::error("H005", format!("nothing at `{wanted}` breaks by itself"))
            .help("a harness part breaks as its package says: `fails stuck at 1 \"..\"`"));
    }
    let e = Diag::error("H005", format!("there is no fault `{wanted}`"));
    let path = wanted.split([' ', '.']).next().unwrap_or(wanted);
    let of_part: Vec<&str> = faults.iter().filter(|f| f.name.split([' ', '.']).next() == Some(path)).map(|f| f.name.as_str()).collect();
    Err(match nihilo_lang::closest(wanted, faults.iter().map(|f| f.name.as_str())) {
        Some(c) => e.help(format!("did you mean `{c}`?")),
        None if !of_part.is_empty() => e.help(format!("there are {}", some(&of_part))),
        None => e.help("`nihilo faults --list` names all of them"),
    })
}

/// `a to b` is also `b to a`.
fn turned(name: &str) -> Option<String> {
    let (a, b) = name.split_once(" to ")?;
    Some(format!("{b} to {a}"))
}

/// Up to eight names.
pub fn some(names: &[&str]) -> String {
    const MOST: usize = 8;
    let first = names.iter().take(MOST).map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    if names.len() > MOST { format!("{first} and {} more", names.len() - MOST) } else { first }
}
