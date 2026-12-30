//! What an attack has destroyed.

use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::judge::{Overload, junction_watts, overloads};
use std::collections::BTreeMap;

/// Human body model: 100 pF behind 1500 ohm.
const BODY_FARADS: f64 = 100e-12;
const BODY_OHMS: f64 = 1500.0;
/// What a pin takes where the datasheet is silent.
const ESD_VOLTS: f64 = 2e3;

pub const SPARK_AMPS: &str = "peak current of a spark through the protection";
pub const SPARK_COULOMBS: &str = "charge of a spark through the protection";
pub const SPARK_VOLTS: &str = "voltage while a spark strikes";
pub const SPARK: &str = "contact discharge";
pub const SPARK_GATE: &str = "voltage between gate and source while a spark strikes";

pub fn is_strike(o: &Overload) -> bool {
    [SPARK_AMPS, SPARK_COULOMBS, SPARK_VOLTS, SPARK, SPARK_GATE].contains(&o.what)
}

/// Heat needs time: an average over less than this counts as spread over it.
pub const HEAT_SECONDS: f64 = 1.0;

/// What a pin's protection survives of a spark: amperes and coulombs.
pub fn spark_limits(d: &Design, part: PartId) -> (f64, f64) {
    let volts = d.def(part).ratings.esd_hbm_volts.unwrap_or(ESD_VOLTS);
    (volts / BODY_OHMS, volts * BODY_FARADS)
}

fn is_signal(pin: &PinDef) -> bool {
    pin.kind.is_digital() || pin.kind == PinKind::Analog
}

/// A signal that may go far below ground has no diode to it, nor to the supply: no current tells what a spark does to it, but
/// its voltage. The solver gives such a pin no protection either.
fn is_wide(pin: &PinDef) -> bool {
    pin.absolute.is_some_and(|a| a.min < -1.0)
}

/// A signal of which the package says neither how high it may go nor which supply its protection leads to.
fn is_untold(pin: &PinDef) -> bool {
    is_signal(pin) && pin.absolute.is_none() && pin.supply.is_none()
}

/// A diode that a chip has between two of its pins, one of them an output for current.
pub struct Own<'a> {
    part: PartId,
    /// Anode and cathode, by the number of the pin, and their nets.
    ends: [(usize, NetId); 2],
    diode: &'a Element,
}

/// The diodes of outputs for motors, valves and the like. Of the protection of signals the simulation itself keeps an account.
pub fn own_diodes(d: &Design) -> Vec<Own<'_>> {
    let of = |(part, p): (PartId, &'_ Part)| {
        let def = d.def(part);
        let inside = |e: &&Element| def.behavior.is_some() && e.kind == ElementKind::Diode;
        let end = |n: &Node| match n {
            Node::Pin(pin) => Some((*pin, d.parts[part].pins[*pin]?)),
            Node::Internal(_) => None,
        };
        let own = |e: &'_ Element| Some([end(e.nodes.first()?)?, end(e.nodes.get(1)?)?]);
        let led =
            |ends: &[(usize, NetId); 2]| ends[0].1 != ends[1].1 && ends.iter().any(|(pin, _)| def.pins[*pin].kind == PinKind::Passive);
        let numbers = p.elements.iter().enumerate().filter(|(_, e)| inside(e)).filter_map(|(i, e)| Some((i, own(e).filter(led)?)));
        numbers.map(|(i, ends)| (part, i, ends)).collect::<Vec<_>>()
    };
    let all = d.real_parts().flat_map(of);
    all.map(|(part, i, ends)| Own { part, ends, diode: &d.parts[part].elements[i] }).collect()
}

/// Voltages of the anode and the cathode of each diode at some moments after a spark, the first at its beginning.
pub type Course = Vec<(f64, Vec<[f64; 2]>)>;

impl Own<'_> {
    pub fn is_of(&self, part: PartId) -> bool {
        self.part == part
    }

    pub fn nets(&self) -> [NetId; 2] {
        self.ends.map(|e| e.1)
    }

    /// What flows forwards at so many volts, by its model at 25 C.
    fn amps(&self, volts: f64) -> f64 {
        const THERMAL_VOLTS: f64 = 0.02569;
        let of = |name| self.diode.params.get(name).copied().unwrap_or(0.0);
        let (is, slope, rs) = (of("is"), of("n") * THERMAL_VOLTS, of("rs"));
        if volts <= 0.0 || is <= 0.0 {
            return 0.0;
        }
        if rs <= 0.0 {
            return is * (volts / slope).exp_m1_();
        }
        // The more flows, the more it takes: halved until no `f64` lies between.
        let (mut low, mut high) = (0.0, volts / rs);
        loop {
            let i = (low + high) / 2.0;
            if i <= low || i >= high {
                return i;
            }
            if slope * (i / is).ln_1p_() + rs * i < volts { low = i } else { high = i }
        }
    }
}

/// What a spark drives through the pins of [`own_diodes`]: amperes at most and coulombs, beyond what flows there anyhow, as in a
/// motor that runs on while its bridge is off. Both courses are of the same moments.
pub fn driven(own: &[Own], struck: &Course, quiet: &Course) -> BTreeMap<PinRef, (f64, f64)> {
    let mut out = BTreeMap::new();
    let mut before: Option<(f64, BTreeMap<PinRef, f64>)> = None;
    for ((at, volts), (_, usual)) in struck.iter().zip(quiet) {
        let mut now = BTreeMap::new();
        for ((o, v), u) in own.iter().zip(volts).zip(usual) {
            let more = (o.amps(v[0] - v[1]) - o.amps(u[0] - u[1])).max(0.0);
            for (pin, _) in o.ends {
                *now.entry(PinRef { part: o.part, pin }).or_insert(0.0) += more;
            }
        }
        for (pin, amps) in &now {
            let (most, charge): &mut (f64, f64) = out.entry(*pin).or_default();
            *most = most.max(*amps);
            *charge += before.as_ref().map_or(0.0, |(then, was)| (at - then) * (was[pin] + amps) / 2.0);
        }
        before = Some((*at, now));
    }
    out
}

/// Damage done by a spark of so many volts into `net`, from the report of the first
/// 10 us and what it drives through the outputs of chips.
pub fn struck(d: &Design, n: &NodeReport, net: NetId, volts: f64, driven: &BTreeMap<PinRef, (f64, f64)>) -> Vec<Overload> {
    let mut out = Vec::new();
    for s in &n.pins {
        let pin = &d.def(s.pin.part).pins[s.pin.pin];
        let mut above = |what, value: f64, limit: f64, unit| {
            if value.abs() > limit.abs() {
                out.push(Overload { part: s.pin.part, subject: d.pin_path(s.pin), what, value, limit, unit });
            }
        };
        // Of a part that is made for the contact it counts what it bears there, see below. It is told of the whole part, so what it lets
        // through to its other pins is in it.
        let at_the_contact = d.parts[s.pin.part].pins[s.pin.pin] == Some(net);
        let ratings = &d.def(s.pin.part).ratings;
        // Whatever comes to a pin for wires through other parts is less than the spark itself.
        let bus = ratings.esd_bus_volts.filter(|_| is_signal(pin) && is_wide(pin));
        if at_the_contact && bus.is_some_and(|l| volts.abs() > l) {
            above(SPARK, volts, bus.unwrap_or(0.0), Unit::Volt);
        }
        let its_contact =
            d.def(s.pin.part).pins.iter().zip(&d.parts[s.pin.part].pins).any(|(p, n)| *n == Some(net) && p.kind != PinKind::Ground);
        let made_for_it = its_contact && ratings.esd_contact_volts.is_some() || bus.is_some_and(|l| at_the_contact || volts.abs() <= l);
        if made_for_it {
            continue;
        }
        let led = driven.get(&s.pin).copied().filter(|_| pin.kind == PinKind::Passive);
        let led = led.or_else(|| (is_signal(pin) && !is_wide(pin)).then_some((s.clamp_amps, s.clamp_coulombs)));
        if let Some((most, charge)) = led {
            // One pin is one finding, by whichever limit is exceeded further.
            let (amps, coulombs) = spark_limits(d, s.pin.part);
            if most * coulombs >= charge * amps {
                above(SPARK_AMPS, most, amps, Unit::Ampere);
            } else {
                above(SPARK_COULOMBS, charge, coulombs, COULOMB);
            }
        } else if let Some(r) = pin.absolute {
            above(SPARK_VOLTS, s.max_volts.max(r.max), r.max, Unit::Volt);
            if s.min_volts < r.min - 1e-3 {
                out.push(Overload {
                    part: s.pin.part,
                    subject: d.pin_path(s.pin),
                    what: SPARK_VOLTS,
                    value: s.min_volts,
                    limit: r.min,
                    unit: Unit::Volt,
                });
            }
        }
    }
    // Nothing leads the charge away from a gate.
    for ((part, p), s) in d.parts.iter().enumerate().zip(&n.parts) {
        let Some((value, limit)) = s.gate_volts.zip(d.def(part).ratings.gate_volts) else { continue };
        if value > limit {
            out.push(Overload { part, subject: p.path.clone(), what: SPARK_GATE, value, limit, unit: Unit::Volt });
        }
    }
    for (part, p) in d.real_parts().filter(|(_, p)| p.pins.contains(&Some(net))) {
        if let Some(limit) = d.def(part).ratings.esd_contact_volts.filter(|l| volts.abs() > *l) {
            out.push(Overload { part, subject: p.path.clone(), what: SPARK, value: volts.abs(), limit, unit: Unit::Volt });
        }
    }
    out
}

pub const SPARK_ACROSS: &str = "voltage across a part while a spark strikes";

pub const SPARK_UNTOLD: &str = "voltage at a pin without a limit while a spark strikes";

pub const BACKWARDS: &str = "voltage below ground at a supply without a lower limit";

pub fn is_unknown(o: &Overload) -> bool {
    [SPARK_ACROSS, SPARK_UNTOLD, BACKWARDS].contains(&o.what)
}

/// Supplies below ground of which the package does not say how far they may go. Nearly every document that says it names 0.3 V:
/// somewhat further down the chip itself becomes a diode, and what that bears depends on who feeds it.
pub fn backwards(d: &Design, n: &NodeReport) -> Vec<Overload> {
    const USUAL: f64 = -0.3;
    let below = |s: &PinStress| {
        let def = d.def(s.pin.part);
        let pin = &def.pins[s.pin.pin];
        let told = pin.absolute.is_some_and(|r| r.min.is_finite());
        let (part, subject) = (s.pin.part, d.pin_path(s.pin));
        (pin.kind == PinKind::PowerIn && !told && !def.is_virtual() && s.min_volts < USUAL).then_some(Overload {
            part,
            subject,
            what: BACKWARDS,
            value: s.min_volts,
            limit: USUAL,
            unit: Unit::Volt,
        })
    };
    n.pins.iter().filter_map(below).collect()
}

/// Resistors and capacitors with more volts across them than any datasheet speaks of, and pins that go higher than anything the
/// package says about the part. Makers test resistors for some seconds at two and a half times their limit (IEC 60115-1), and
/// ceramic capacitors as well (IEC 60384-22); what they bear for nanoseconds hardly one tells, and some bear a lot more.
pub fn beyond_knowledge(d: &Design, n: &NodeReport) -> Vec<Overload> {
    const TESTED: f64 = 2.5;
    let one = |(part, p): (PartId, &Part)| {
        if !matches!(d.def(part).class, PartClass::Resistor | PartClass::Capacitor) {
            return None;
        }
        let limit = d.def(part).ratings.volts.or_else(|| p.params.get("volts").map(|q| q.value))?;
        let value = n.parts.get(part)?.peak_volts.abs();
        (value > TESTED * limit).then(|| Overload { part, subject: p.path.clone(), what: SPARK_ACROSS, value, limit, unit: Unit::Volt })
    };
    let untold = |s: &PinStress| {
        let def = d.def(s.pin.part);
        // What the package says of the gate of a transistor is judged as harm.
        if def.is_virtual() || def.ratings.gate_volts.is_some() || !is_untold(&def.pins[s.pin.pin]) {
            return None;
        }
        let told = def.pins.iter().flat_map(|p| [p.absolute, p.operating]).flatten().map(|r| r.max);
        let supplies = d.parts[s.pin.part].pins.iter().flatten().filter_map(|n| d.nets[*n].volts);
        let limit = told.chain(supplies).fold(0.0, f64::max);
        let (part, subject) = (s.pin.part, d.pin_path(s.pin));
        (s.max_volts > limit).then_some(Overload { part, subject, what: SPARK_UNTOLD, value: s.max_volts, limit, unit: Unit::Volt })
    };
    d.real_parts().filter_map(one).chain(n.pins.iter().filter_map(untold)).collect()
}

/// There is no unit for charge; its symbol is added where it is shown.
const COULOMB: Unit = Unit::One;

/// Heat of the surges in a report over so many seconds: all of its heat but what the mean current makes at a junction.
fn bursts(d: &Design, n: &mut NodeReport, seconds: f64) {
    for (part, p) in n.parts.iter_mut().enumerate() {
        p.burst_joules = (p.avg_watts - junction_watts(d, part, p.avg_amps)).max(0.0) * seconds;
    }
}

/// Damage done by anything else, from a report over so many seconds.
pub fn loaded(d: &Design, n: &NodeReport, seconds: f64, hottest: Option<f64>) -> Vec<Overload> {
    let share = (seconds / HEAT_SECONDS).min(1.0);
    let mut n = n.clone();
    bursts(d, &mut n, seconds);
    for p in &mut n.parts {
        p.avg_watts *= share;
        p.lasting_watts = None;
        p.avg_amps *= share;
        if let Some(b) = &mut p.beside {
            b.avg_amps *= share;
        }
    }
    limits(d, &n, hottest)
}

fn limits(d: &Design, n: &NodeReport, hottest: Option<f64>) -> Vec<Overload> {
    match hottest {
        None => overloads(d, n),
        Some(celsius) => {
            let mut d = d.clone();
            d.limits.ambient_c.max = celsius;
            overloads(&d, n)
        }
    }
}

/// What fine tolerances may see exceeded, from a run with coarse ones. `seconds` is
/// how long the run took, `attack` how much of it the attack.
pub fn nearly(d: &Design, n: &NodeReport, seconds: f64, attack: f64, hottest: Option<f64>) -> Vec<Overload> {
    // The solver leaves a millivolt, and protection has 2 ohm.
    const VOLTS: f64 = 1.01;
    const BELOW_GROUND: f64 = 0.01;
    const CLAMP_AMPS: f64 = 0.6e-3;
    const AMPS: f64 = 1.05;
    let crowded = seconds / attack.min(seconds).max(HEAT_SECONDS);
    let mut n = n.clone();
    for s in &mut n.pins {
        s.max_volts *= VOLTS;
        s.min_volts -= BELOW_GROUND;
        s.drive_amps *= AMPS;
        if s.clamp_sustained_amps > 0.0 {
            s.clamp_sustained_amps += CLAMP_AMPS;
        }
    }
    bursts(d, &mut n, seconds);
    for p in &mut n.parts {
        p.burst_joules *= AMPS;
        p.avg_watts *= AMPS * crowded.max(1.0);
        p.lasting_watts = None;
        p.avg_amps *= AMPS * crowded.max(1.0);
        p.peak_amps *= AMPS;
        p.peak_volts *= VOLTS;
        if let Some(b) = &mut p.beside {
            b.avg_amps *= AMPS * crowded.max(1.0);
            b.peak_amps *= AMPS;
            b.peak_volts *= VOLTS;
        }
    }
    limits(d, &n, hottest)
}

/// An overload, and the supply that the part of it feeds, where that stayed down all the while.
#[derive(Clone, Debug)]
pub struct Harm {
    pub load: Overload,
    pub hung: Option<Hung>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung {
    pub net: NetId,
    pub volts: f64,
    pub nominal: f64,
}

/// The supply that a part feeds, if it never came near its voltage in this time: what the part suffers
/// then comes from whatever holds that down. Not so if the part itself gets too little.
pub fn hung(d: &Design, n: &NodeReport, part: PartId) -> Option<Hung> {
    const DOWN: f64 = 0.9;
    let on = |kind: PinKind| {
        let pins = d.parts[part].pins.iter().enumerate().filter(move |(pin, _)| d.def(part).pins[*pin].kind == kind);
        pins.filter_map(|(_, net)| *net).filter(|net| *net != d.ground)
    };
    let low = |net: NetId| {
        let (nominal, s) = (d.nets[net].volts.filter(|v| *v > 0.0)?, n.nets[net]);
        (s.max_volts < DOWN * nominal).then_some(Hung { net, volts: s.avg_volts, nominal })
    };
    let starves = on(PinKind::PowerIn).any(|net| low(net).is_some());
    on(PinKind::PowerOut).filter(|_| !starves).find_map(low)
}

/// A signal that has nothing but resistors on its net, and gets more volts than its table allows. What its package says of the human
/// body model it has borne: less current than that and less charge warm its protection less.
pub struct Fed {
    pub net: NetId,
    /// What the limits are counted from, if it is not ground.
    pub against: Option<NetId>,
    limits: Range,
    siemens: f64,
    amps: f64,
    coulombs: f64,
    /// V beyond the limit, as the report has it.
    beyond: f64,
}

pub fn fed_by_resistors(d: &Design, o: &Overload) -> Option<Fed> {
    let def = d.def(o.part);
    let number = def.pin(o.subject.rsplit('.').next()?)?;
    let (pin, net) = (&def.pins[number], d.parts[o.part].pins[number]?);
    let (against, limits) = match o.what {
        "voltage above its supply" => {
            let supply = d.parts[o.part].pins[def.pin(pin.supply.as_deref()?)?]?;
            (Some(supply).filter(|n| *n != d.ground), Range::new(f64::NEG_INFINITY, o.limit))
        }
        "voltage" => (None, pin.absolute?),
        _ => return None,
    };
    let volts = def.ratings.esd_hbm_volts.filter(|_| is_signal(pin))?;
    let mut siemens = 0.0;
    for (r, _) in d.pins_on(net).filter(|(r, _)| (r.part, r.pin) != (o.part, number)) {
        let ohms = d.parts[r.part].params.get("value").filter(|_| d.def(r.part).class == PartClass::Resistor)?;
        siemens += 1.0 / ohms.value;
    }
    let beyond = (o.value - o.limit).abs();
    let (amps, coulombs) = (volts / BODY_OHMS, volts * BODY_FARADS);
    (siemens > 0.0 && siemens.is_finite()).then_some(Fed { net, against, limits, siemens, amps, coulombs, beyond })
}

/// One wave less another, at every moment at which either has a point.
pub fn above(wave: &[(f64, f64)], base: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let (mut out, mut i, mut j) = (Vec::with_capacity(wave.len() + base.len()), 0, 0);
    let at = |w: &[(f64, f64)], next: usize, t: f64| match (next.checked_sub(1).map(|p| w[p]), w.get(next)) {
        (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0),
        (_, Some(b)) => b.1,
        (Some(a), None) => a.1,
        (None, None) => 0.0,
    };
    while i < wave.len() || j < base.len() {
        let t = [wave.get(i), base.get(j)].into_iter().flatten().map(|p| p.0).fold(f64::INFINITY, f64::min);
        out.push((t, at(wave, i, t) - at(base, j, t)));
        i += usize::from(wave.get(i).is_some_and(|p| p.0 <= t));
        j += usize::from(base.get(j).is_some_and(|p| p.0 <= t));
    }
    out
}

impl Fed {
    /// Whether the resistors let no more through while it is beyond its limits than a body that is discharged into it. `volts` are at some
    /// moments those of the pin above what its limits are counted from.
    pub fn is_borne(&self, volts: &[(f64, f64)]) -> bool {
        let beyond = |v: f64| (v - self.limits.max).max(self.limits.min - v).max(0.0);
        let most = volts.iter().map(|x| beyond(x.1)).fold(0.0, f64::max);
        let seconds = |w: &[(f64, f64)]| (w[1].0 - w[0].0) * (beyond(w[0].1) + beyond(w[1].1)) / 2.0;
        let charge = volts.windows(2).map(seconds).sum::<f64>() * self.siemens;
        // Whoever has not seen what the report has seen cannot say anything about it.
        most >= 0.8 * self.beyond && most.max(self.beyond) * self.siemens <= self.amps && charge <= self.coulombs
    }
}

/// Each overload once, where it was worst.
pub fn worst(all: impl IntoIterator<Item = Overload>) -> Vec<Overload> {
    let mut out: Vec<Overload> = Vec::new();
    for o in all {
        match out.iter_mut().find(|x| is_same(x, &o)) {
            Some(x) if excess(&o) > excess(x) => *x = o,
            Some(_) => {}
            None => out.push(o),
        }
    }
    out
}

/// Too much and too little of the same are two things.
fn is_same(a: &Overload, b: &Overload) -> bool {
    let is_above = |o: &Overload| o.value > o.limit;
    (&a.subject, a.what, is_above(a)) == (&b.subject, b.what, is_above(b))
}

/// Beyond a limit of 0 everything is infinitely much, so there the values are compared.
fn excess(o: &Overload) -> f64 {
    if o.limit == 0.0 { o.value.abs() } else { (o.value / o.limit).abs() }
}

/// Whether the attack is to blame: the device does not do this to itself, or a good
/// deal less.
pub fn is_news(o: &Overload, own: &[Overload]) -> bool {
    const WORSE: f64 = 1.1;
    !own.iter().any(|x| is_same(x, o) && excess(o) <= WORSE * excess(x))
}

/// Whether fine tolerances may find news where coarse ones found something `near` a
/// limit. The undisturbed device does `own` to itself, and comes `own_near`.
pub fn may_be_news(near: &[Overload], own: &[Overload], own_near: &[Overload]) -> bool {
    near.iter().any(|o| !own.iter().any(|x| is_same(x, o)) || is_news(o, own_near))
}

/// Amperes, volts.. of a load as text. Charge has no unit of its own in the IR.
pub fn amount(o: &Overload, value: f64) -> String {
    let rounded = format!("{value:.3e}").parse().unwrap_or(value);
    if o.what == SPARK_COULOMBS { format!("{}C", format_si(rounded, Unit::One)) } else { format_si(rounded, o.unit) }
}

#[cfg(test)]
mod tests {
    use super::super::sample::healthy;
    use super::*;

    /// A device at which nothing happens, but for what one pin and one part suffer.
    fn report(d: &Design, pin: PinStress, part: PartId, load: PartStress) -> NodeReport {
        let mut parts = vec![PartStress::default(); d.parts.len()];
        parts[part] = load;
        NodeReport {
            end: None,
            airs: Vec::new(),
            batteries: Vec::new(),
            nowhere: Vec::new(),
            undebugged: Vec::new(),
            unseen: Vec::new(),
            readings: Vec::new(),
            events: Vec::new(),
            unread: 0,
            tried: None,
            strains: Vec::new(),
            worn: Vec::new(),
            hanging: Vec::new(),
            consoles: Default::default(),
            lines: Default::default(),
            log: Vec::new(),
            supply: SupplyUse::default(),
            busy: Vec::new(),
            parts,
            pins: vec![pin],
            nets: vec![NetStress::default(); d.nets.len()],
            frames: Vec::new(),
            warmth: Vec::new(),
            firmware: Vec::new(),
            waves: Vec::new(),
            laborious: None,
            silent: Vec::new(),
        }
    }

    fn spark(d: &Design, path: &str, clamp_amps: f64, clamp_coulombs: f64) -> PinStress {
        let (part, pin) = path.split_once('.').unwrap();
        let part = d.part_by_path(part).unwrap();
        PinStress {
            pin: PinRef { part, pin: d.def(part).pin(pin).unwrap() },
            min_volts: 0.0,
            max_volts: 3.9,
            over_supply_volts: 0.6,
            drive_amps: 0.0,
            clamp_amps,
            clamp_coulombs,
            clamp_sustained_amps: 0.0,
            doubtful: 0,
            held: false,
            read: None,
        }
    }

    /// The processor is rated for 4 kV of the human body model: 2.67 A and 0.4 uC.
    #[test]
    fn what_a_pin_takes_of_a_spark() {
        let d = healthy(&[]);
        let net = d.net_by_name("GND").unwrap();
        let what = |amps, coulombs| -> Vec<_> {
            let n = report(&d, spark(&d, "mcu.PD6", amps, coulombs), 0, PartStress::default());
            struck(&d, &n, net, 8e3, &BTreeMap::new()).into_iter().map(|o| (o.subject, o.what)).collect()
        };
        let pin = || "mcu.PD6".to_string();
        assert!(what(2.6, 0.39e-6).is_empty());
        assert_eq!(what(2.7, 0.39e-6), [(pin(), SPARK_AMPS)]);
        assert_eq!(what(2.6, 0.41e-6), [(pin(), SPARK_COULOMBS)]);
        assert_eq!(what(9.6, 1.2e-6), [(pin(), SPARK_AMPS)], "the one that is exceeded further");
    }

    /// 12 V beyond the limit that die away with 0.1 us, through 10 kohm: 1.2 mA and 1.2 mA x 0.1 us = 0.12 nC, where 1 kV of the human
    /// body model are 0.67 A and 0.1 uC. For as long as that charge takes, 83 us, it may stay so, and not for a second. Through 10 ohm it
    /// is too much current at once.
    #[test]
    fn a_pin_behind_a_resistor() {
        let fed = |ohms: f64| Fed {
            net: 1,
            against: None,
            limits: nihilo_ir::Range::new(-60.0, 5.0),
            siemens: 1.0 / ohms,
            amps: 1e3 / BODY_OHMS,
            coulombs: 1e3 * BODY_FARADS,
            beyond: 12.0,
        };
        let falls = |tau: f64| (0..=500).map(|i| i as f64 / 50.0).map(|x| (x * tau, 17.0 * (-x).exp_())).collect::<Vec<_>>();
        assert!(fed(10e3).is_borne(&falls(0.1e-6)));
        assert!(!fed(10.0).is_borne(&falls(0.1e-6)));
        assert!(fed(10e3).is_borne(&[(0.0, 17.0), (80e-6, 17.0)]));
        assert!(!fed(10e3).is_borne(&[(0.0, 17.0), (87e-6, 17.0)]));
        assert!(!fed(10e3).is_borne(&[(0.0, 17.0), (1.0, 17.0)]));
        assert!(!fed(10e3).is_borne(&[(0.0, 8.0), (1e-6, 5.0)]), "not all of it was seen");
        // A supply that jumps and a pin that follows it.
        let (pin, zero) = ([(0.0, 0.0), (1.0, 0.0), (2.0, -24.0)], [(0.0, 0.0), (1.0, 0.0), (1.0, -24.0), (3.0, -24.0)]);
        assert_eq!(above(&pin, &zero), [(0.0, 0.0), (1.0, 0.0), (1.0, 24.0), (2.0, 0.0), (3.0, 0.0)]);
    }

    /// A part that is made for the contact is measured by what it bears there, and only there.
    #[test]
    fn a_part_for_the_contact_itself() {
        let mut d = healthy(&[]);
        let pin = |d: &Design| spark(d, "mcu.PD6", 5.0, 0.1e-6);
        let (part, number) = (pin(&d).pin.part, pin(&d).pin.pin);
        let at_the_pin = d.parts[part].pins[number].unwrap();
        let elsewhere = d.net_by_name("GND").unwrap();
        let def = d.parts[part].def;
        d.defs[def].ratings.esd_contact_volts = Some(8e3);
        d.defs[def].pins[number].kind = PinKind::Passive;
        d.defs[def].pins[number].absolute = Some(nihilo_ir::Range::new(-0.3, 1.0));
        let what = |net, volts| {
            let n = report(&d, pin(&d), 0, PartStress::default());
            struck(&d, &n, net, volts, &BTreeMap::new()).into_iter().map(|o| o.what).collect::<Vec<_>>()
        };
        assert!(what(at_the_pin, 8e3).is_empty());
        assert_eq!(what(at_the_pin, 15e3), [SPARK]);
        assert!(what(elsewhere, 8e3).contains(&SPARK_VOLTS));
    }

    /// What the TPD2S701 lets through to its side of the chip is in its rating for the socket (datasheet, page 1); it is none for a
    /// spark elsewhere.
    #[test]
    fn a_part_for_the_contact_bears_it_as_a_whole() {
        let mut d = healthy(&[]);
        let behind = PinStress { min_volts: -0.8, max_volts: 3.0, ..spark(&d, "mcu.PD6", 0.0, 0.0) };
        let (part, number) = (behind.pin.part, behind.pin.pin);
        let def = d.parts[part].def;
        d.defs[def].ratings.esd_contact_volts = Some(8e3);
        d.defs[def].pins[number].kind = PinKind::Passive;
        d.defs[def].pins[number].absolute = Some(nihilo_ir::Range::new(-0.3, 5.0));
        let own = d.parts[part].pins[number];
        let pins = d.def(part).pins.iter().zip(&d.parts[part].pins);
        let at_the_socket = pins.filter(|(p, n)| p.kind != PinKind::Ground && **n != own).find_map(|(_, n)| *n).unwrap();
        let elsewhere = (0..d.nets.len()).find(|n| !d.parts[part].pins.contains(&Some(*n))).unwrap();
        let what = |net, volts| {
            let n = report(&d, behind, 0, PartStress::default());
            struck(&d, &n, net, volts, &BTreeMap::new()).into_iter().map(|o| o.what).collect::<Vec<_>>()
        };
        assert!(what(at_the_socket, 8e3).is_empty());
        assert_eq!(what(at_the_socket, 15e3), [SPARK]);
        assert_eq!(what(elsewhere, 8e3), [SPARK_VOLTS]);
    }

    /// A wire of RS-485 may go to 70 V either way, so nothing in the simulation leads the spark away from it, and no current tells.
    /// The THVD2450 bears 12 kV there itself, by its datasheet, page 4, and at no other pin.
    #[test]
    fn a_transceiver_that_bears_it_itself() {
        let mut d = healthy(&[]);
        let struck_at = |d: &Design, at: bool, volts: f64| {
            let s = PinStress { max_volts: 4e3, clamp_amps: 0.0, clamp_coulombs: 0.0, ..spark(d, "mcu.PD6", 0.0, 0.0) };
            let net = if at { d.parts[s.pin.part].pins[s.pin.pin].unwrap() } else { d.net_by_name("GND").unwrap() };
            struck(d, &report(d, s, 0, PartStress::default()), net, volts, &BTreeMap::new())
                .into_iter()
                .map(|o| (o.what, o.limit))
                .collect::<Vec<_>>()
        };
        let PinRef { part, pin } = spark(&d, "mcu.PD6", 0.0, 0.0).pin;
        let def = d.parts[part].def;
        (d.defs[def].pins[pin].supply, d.defs[def].pins[pin].absolute) = (None, Some(nihilo_ir::Range::new(-70.0, 70.0)));
        assert_eq!(struck_at(&d, true, 8e3), [(SPARK_VOLTS, 70.0)]);
        d.defs[def].ratings.esd_bus_volts = Some(12e3);
        assert!(struck_at(&d, true, 8e3).is_empty() && struck_at(&d, false, 8e3).is_empty());
        assert_eq!(struck_at(&d, true, 15e3), [(SPARK, 12e3)]);
        d.defs[def].pins[pin].absolute = Some(nihilo_ir::Range::new(-0.3, 5.5));
        d.defs[def].pins[pin].kind = PinKind::PowerIn;
        assert_eq!(struck_at(&d, true, 8e3), [(SPARK_VOLTS, 5.5)]);
    }

    /// The M7 behind a plug with 12 V, which charges 10 uF and then carries 0.3 A: 33 A for a microsecond, by the solver, and
    /// 0.3 A x (1.577 x 25.69 mV x ln(0.3 / 1.2e-11) + 73 mohm x 0.3 A) in every second. A second of 5 A is no surge.
    #[test]
    fn a_plug_goes_in() {
        let mut d = healthy(&[]);
        let part = d.part_by_path("dled").unwrap();
        let id = d.parts[part].def;
        d.defs[id].ratings = Ratings { peak_amps: Some(30.0), surge_seconds: Some(8.3e-3), ..Ratings::default() };
        d.parts[part].elements[0].params.extend([("is", 1.2e-11), ("n", 1.577), ("rs", 0.073)].map(|(k, v)| (k.to_string(), v)));
        let found = |amps: f64| {
            let watts = amps * (1.577 * 0.02569 * (amps / 1.2e-11f64).ln_() + 0.073 * amps);
            let load = PartStress { peak_amps: 33.0, avg_amps: amps, avg_watts: watts, ..PartStress::default() };
            loaded(&d, &report(&d, spark(&d, "mcu.PD6", 0.0, 0.0), part, load), 1.0, None).len()
        };
        assert_eq!((found(0.3), found(5.0)), (0, 1));
    }

    /// 1/8 W kills a resistor of 1/10 W, but not within a tenth of a second.
    #[test]
    fn heat_takes_time() {
        let d = healthy(&[]);
        let part = d.part_by_path("rled").unwrap();
        let load = PartStress { avg_watts: 0.125, ..PartStress::default() };
        let n = report(&d, spark(&d, "mcu.PD6", 0.0, 0.0), part, load);
        assert!(loaded(&d, &n, 0.1, None).is_empty());
        let found = loaded(&d, &n, 1.0, None);
        assert_eq!(found.iter().map(|o| (o.subject.as_str(), o.what)).collect::<Vec<_>>(), [("rled", "heat")]);
        assert_eq!(nearly(&d, &n, 1.0, 1.0, None).len(), 1);
    }

    #[test]
    fn what_a_device_does_to_itself_is_no_news() {
        let load = |subject: &str, value| Overload {
            part: 0,
            subject: subject.into(),
            what: "current through the protection",
            value,
            limit: 4e-3,
            unit: Unit::Ampere,
        };
        let own = worst([load("mcu.PD6", 4.03e-3), load("mcu.PD6", 4.1e-3)]);
        assert_eq!(own.iter().map(|o| o.value).collect::<Vec<_>>(), [4.1e-3]);
        let news = |subject: &str, value| is_news(&load(subject, value), &own);
        assert!(!news("mcu.PD6", 4.4e-3) && news("mcu.PD6", 5.2e-3) && news("mcu.PD5", 4.1e-3));
    }

    /// Who dips a little below ground is still killed by too much.
    #[test]
    fn two_limits_of_one_pin() {
        let volts = |value, limit| {
            let subject = "env.VDD".into();
            Overload { part: 0, subject, what: "voltage", value, limit, unit: Unit::Volt }
        };
        let (low, high) = (volts(-0.36, -0.3), volts(5.0, 4.0));
        assert!(is_news(&high, std::slice::from_ref(&low)) && is_news(&low, std::slice::from_ref(&high)));
        assert_eq!(worst([low, high]).len(), 2);
    }

    /// What is 10 mV within its limits with coarse tolerances is worth a second look.
    #[test]
    fn worse_beyond_a_limit_of_zero() {
        let over = |value: f64| Overload { part: 0, subject: "r".into(), what: "voltage", value, limit: 0.0, unit: Unit::Volt };
        assert!(is_news(&over(-5.0), &[over(-0.5)]) && !is_news(&over(-0.52), &[over(-0.5)]));
        assert_eq!(worst([over(-0.5), over(-5.0), over(-1.0)]).iter().map(|o| o.value).collect::<Vec<_>>(), [-5.0]);
    }

    #[test]
    fn close_to_either_limit() {
        let d = healthy(&[]);
        let near = |min_volts, max_volts| {
            let supply = PinStress { min_volts, max_volts, clamp_amps: 0.0, ..spark(&d, "env.VDD", 0.0, 0.0) };
            nearly(&d, &report(&d, supply, 0, PartStress::default()), 1.0, 1.0, None).len()
        };
        assert_eq!([near(0.0, 3.3), near(-0.295, 3.3), near(0.0, 3.99)], [0, 1, 1]);
    }

    /// A regulator at 145 of 150 degrees keeps its limit, so 155 are worth a second look.
    /// Coarse tolerances make 150.3 and 160.8 of them.
    #[test]
    fn who_keeps_a_limit_is_not_excused() {
        let hot = |value| Overload {
            part: 0,
            subject: "ldo".into(),
            what: "chip temperature on the hottest day",
            value,
            limit: 150.0,
            unit: Unit::Celsius,
        };
        assert!(may_be_news(&[hot(160.8)], &[], &[hot(150.3)]));
        assert!(!may_be_news(&[hot(160.0)], &[hot(152.0)], &[hot(155.0)]));
        assert!(may_be_news(&[hot(180.0)], &[hot(152.0)], &[hot(155.0)]));
    }
}
