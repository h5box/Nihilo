//! The attacks a device gives occasion to.

use super::acts::What;
use super::attack::{Attack, CONNECTED, Cause, During, Move, Start, TURNED, time, volts};
use super::cable::{exchange, inductance, pairs};
use super::device::{Button, Contact, Feed, Knob, Serial, Surface, feet, handled, is_told_by_the_world, is_usb, neighbours, rails};
use super::moments::Moment;
use super::random::Random;
use super::stop::Cut;
use super::unseen::Unseen;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::Injection;
use std::collections::BTreeMap;

/// In the order of the report.
pub const CATEGORIES: [&str; 12] =
    ["supply", "esd", "miswire", "bus", "serial", "power-loss", "temperature", "operator", "second-blow", "tolerance", "stimulus", "clock"];

/// A scenario so many times as long as the usual one, and as one second, shows a device that has been at
/// work for long.
const LATE: f64 = 3.0;

/// A clamp, a wire, a soldering iron.
const WIRE_OHMS: f64 = 0.1;

/// A diode that takes a spark.
#[derive(Clone, Debug)]
pub struct Clamp {
    pub package: String,
    /// Which one, if the package has several.
    pub mpn: Option<String>,
    /// Where it begins to conduct.
    pub volts: f64,
    /// The largest pulse that it bears.
    pub amps: f64,
}

/// What is known about the device before the first attack.
pub struct Facts<'a> {
    pub d: &'a Design,
    pub surface: Surface,
    /// Length of the scenario by which most attacks are judged.
    pub seconds: f64,
    /// When nothing happens on any bus, and when something does.
    pub idle: f64,
    pub busy: Option<f64>,
    /// Per bus.
    pub moments: Vec<Vec<Moment>>,
    /// Per feed, what it does when it goes.
    pub cuts: Vec<Cut>,
    /// What only happens when every cable goes: a neighbour on a serial line feeds the
    /// device through its input, and so does a second supply.
    pub blackout: Cut,
    /// Seconds after power-up at which something begins: a part starts, a bus
    /// awakes.
    pub events: Vec<f64>,
    /// What the firmware understands, as far as one can see.
    pub commands: Vec<Vec<u8>>,
    /// Resistors one can order, ohms, in ascending order.
    pub resistors: Vec<f64>,
    /// Diodes that take a spark, the smallest first.
    pub clamps: Vec<Clamp>,
    /// Buttons that a scenario presses, with its name and length.
    pub pressed: Vec<(PartId, String, f64)>,
    /// Loads that nothing has switched on when these attacks are made.
    pub elsewhere: Vec<AtWork>,
    /// Feeds that are away in the usual scenario, and the one that judges what happens to them.
    pub plugged: Vec<(String, String)>,
    /// What the world does to the device and the usual scenario does not show.
    pub unseen: Vec<Unseen>,
    /// Scenarios that look at how pieces of the world differ.
    pub lookers: Vec<String>,
    /// Scenarios that whole devices of other pieces are played through.
    pub played: Vec<String>,
    /// Those in which nobody tried other pieces, and their seconds.
    pub untried: Vec<(String, f64)>,
    pub seed: u64,
}

impl Facts<'_> {
    pub fn attacks(&self) -> Vec<Attack> {
        let mut all = Vec::new();
        self.supply(&mut all);
        self.sparks(&mut all);
        self.miswire(&mut all);
        self.exchanged(&mut all);
        self.bus(&mut all);
        self.serial(&mut all);
        self.power_loss(&mut all);
        self.temperature(&mut all);
        self.operator(&mut all);
        self.twice(&mut all);
        self.tolerance(&mut all);
        self.stimulus(&mut all);
        self.at_the_charger(&mut all);
        self.at_work(&mut all);
        self.late(&mut all);
        all.sort_by_key(|a| CATEGORIES.iter().position(|c| *c == a.category));
        unambiguous(&mut all);
        all
    }

    /// What disturbs a line or a bus of the device once more at the end of the longest scenario: some
    /// firmware only tries again for a while after its start.
    fn late(&self, out: &mut Vec<Attack>) {
        let longest = self.d.scenarios.iter().map(|s| s.duration).fold(0.0, f64::max);
        if longest < LATE * self.seconds.max(1.0) {
            return;
        }
        let talks = |c: &Cause| matches!(c, Cause::Wire { .. } | Cause::Bus { .. } | Cause::Serial { .. });
        let again = |a: &Attack| {
            let Start::Working(at) = a.start else { return None };
            let same = a.speaks && talks(&a.cause) && a.impossible.is_none();
            let name = format!("{}, {} later", a.name, time(longest));
            same.then(|| Attack { name, start: Start::Working(longest + at), speaks: false, ..a.clone() })
        };
        let late: Vec<Attack> = out.iter().filter_map(again).collect();
        out.extend(late);
    }

    /// Several rounds of whatever the device does: to it this is no different from
    /// something that stays. How long a round is shows in its scenario.
    fn for_good(&self) -> f64 {
        (2.4 * self.seconds).max(2.0)
    }

    /// The two states in which most attacks find a device at work.
    fn phases(&self) -> impl Iterator<Item = (&'static str, f64)> {
        let both = [("at rest", Some(self.idle)), ("while the bus is busy", self.busy)];
        both.into_iter().filter_map(|(when, at)| Some((when, at?)))
    }

    fn random(&self, name: &str) -> Random {
        Random::new(self.seed, name)
    }

    fn supply(&self, out: &mut Vec<Attack>) {
        let fixed = self.surface.fixed_feeds.iter().map(|name| (name.as_str(), "it has no source whose voltage could be changed"));
        let nothing = self.surface.feeds.is_empty() && self.surface.fixed_feeds.is_empty();
        let none = nothing.then_some(("", "no part of the harness feeds the device"));
        for (name, why) in fixed.chain(none) {
            let what = if name.is_empty() { "of any kind".to_string() } else { name.to_string() };
            let a = Attack::new("supply", what, Cause::Supply { feed: name.into() });
            out.push(Attack { impossible: Some(why.into()), ..a });
        }
        for f in &self.surface.feeds {
            let cause = || Cause::Supply { feed: f.name.clone() };
            let new = |what: String| Attack::new("supply", format!("{} {what}", f.name), cause());
            let range = f.range();
            let ends = [range.min, range.max];
            for v in ends.into_iter().filter(|_| range.min < range.max) {
                let a = new(format!("at {}", volts(v))).owes(During::Everything);
                out.push(a.volts(0.0, f, v).volts(self.seconds, f, f.volts));
            }
            if (f.contact.is_some() || f.cells) && !f.usb {
                self.wrong_supply(f, out);
            }
            for share in [0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1] {
                let v = f.volts * share;
                let a = new(format!("sags to {}", volts(v))).speaks(share == 0.5);
                out.push(a.volts(0.0, f, v).volts(0.3, f, f.volts));
            }
            let a = new("falls and rises slowly".into());
            out.push(ramp(ramp(a, f, f.volts, 0.0, 0.0, SLOWLY), f, 0.0, f.volts, SLOWLY, SLOWLY));
            for ohms in [0.25, 1.0, 3.0] {
                let owed = if f.usb && ohms <= USB_CABLE_OHMS { During::Everything } else { During::Nothing };
                let a = new(format!("behind {} of cable", format_si(ohms, Unit::Ohm))).owes(owed);
                out.push(a.at(0.0, f.cable(ohms)).at(self.seconds, f.cable(0.0)));
            }
            out.push(self.bouncing_plug(f, new("bounces while it is plugged in".into())));
            if f.contact.is_some() {
                let a = self.hot_plug(f, new("plugged in under voltage".into()));
                out.push(Attack { rewires: true, ..a });
            }
            // The ripple takes the place of the source. It cannot stand in for a charger that was talked into another voltage.
            let as_agreed = self.d.nets[f.net].volts.is_none_or(|v| !f.usb || v <= super::device::USB_VOLTS.max);
            for hertz in [100.0, 1e3, 1e4, 1e5, 1e6].into_iter().filter(|_| !f.battery && as_agreed) {
                let a = new(format!("with ripple of {}", format_si(hertz, Unit::Hertz))).owes(During::Everything);
                let amplitude = (range.max - f.volts).min(f.volts - range.min).max(0.0);
                let seconds = (RIPPLE_PERIODS / hertz).min(self.seconds).max(0.03);
                let sine = Injection::Sine { offset: f.volts, amplitude, hertz, ohms: f.ohms.max(0.01) };
                out.push(
                    a.at(0.0, Move::Inject(f.net, sine))
                        .at(0.0, f.pull())
                        .at(seconds, f.plug())
                        .at(seconds, Move::Inject(f.net, Injection::None)),
                );
            }
        }
    }

    /// Which way round a cell lies, if it says so.
    fn turned(&self, part: PartId) -> Option<f64> {
        self.surface.knobs.iter().find(|k| k.part == part && k.stimulus == TURNED).map(|k| k.default)
    }

    /// What a plug allows that fits other supplies as well. A person has the supply on before the plug goes in.
    fn wrong_supply(&self, f: &Feed, out: &mut Vec<Attack>) {
        let new = |what: String| Attack::new("supply", format!("{} {what}", f.name), Cause::Supply { feed: f.name.clone() });
        let a = new("reversed".into()).first(true).from(Start::Starting(0.0));
        out.push(match self.turned(f.part) {
            // The cell knows what its holder makes of that.
            Some(usual) => {
                let turn = |value| Move::Set { part: f.part, stimulus: TURNED.into(), value, over: 0.0 };
                a.at(0.0, turn(1.0 - usual)).at(1.0, turn(usual))
            }
            // Both poles change places, so that whatever sits in the way back sees it, too.
            None if f.bare => {
                // Its knob does not go below nothing.
                let set = |volts| Move::Source { part: f.part, element: f.element.clone(), volts };
                let a = a.at(0.0, f.pull()).at(0.0, set(-f.volts)).at(PLUGS, f.plug());
                a.at(1.0, f.pull()).at(1.0, set(f.volts)).at(1.0 + PLUGS, f.plug())
            }
            None => {
                let way_back = self.d.parts[f.part].pins.iter().zip(&self.d.def(f.part).pins).find(|(_, p)| p.kind == PinKind::Ground);
                let whole = way_back.is_none_or(|(net, _)| *net == Some(self.d.ground));
                let short = Injection::Source { volts: -f.volts, ohms: f.ohms };
                let a = a.at(0.0, f.pull()).at(0.0, Move::Inject(f.net, short));
                let a = a.at(1.0, Move::Inject(f.net, Injection::None)).at(1.0, f.plug());
                let why = "something lies between its other pole and the ground of the device, and a voltage in its inside cannot be turned round";
                Attack { impossible: (!whole).then(|| why.into()), ..a }
            }
        });
        if f.contact.is_none() {
            return;
        }
        let common = [5.0, 9.0, 12.0, 24.0];
        for v in common.into_iter().filter(|v| *v > 1.2 * f.volts).take(2) {
            out.push(new(format!("at {}", volts(v))).volts(0.0, f, v).volts(1.0, f, f.volts));
        }
    }

    /// The voltage is there before the contact is made: the coil of the cable and the capacitors
    /// at the inlet swing. They are empty, as after a night without supply: what a second leaves in them
    /// would take from the swing.
    fn hot_plug(&self, f: &Feed, a: Attack) -> Attack {
        let coil = |there| inductance(self.d, f.pin, there);
        let a = a.all_at(0.0, self.surface.unplug(self.d, true)).at(0.5, coil(true));
        let has_a_cell = |net| self.d.pins_on(net).any(|(r, _)| self.d.def(r.part).class == PartClass::Battery);
        let supplies = rails(self.d).map(|(net, ..)| net).filter(|net| *net != f.net && !has_a_cell(*net));
        let empties = supplies.chain([f.net]).fold(a, |a, net| a.hold(0.5, 0.49, net, 0.0, EMPTIES_OHMS));
        let a = empties.at(1.0, f.plug());
        a.at(1.0 + SWINGS, coil(false)).all_at(1.0 + SWINGS, self.surface.unplug(self.d, false))
    }

    /// Finds the device without supply for a second, and so without any cable that could
    /// feed it.
    fn bouncing_plug(&self, f: &Feed, mut a: Attack) -> Attack {
        let mut r = self.random(&a.name);
        a = a.all_at(0.0, self.surface.unplug(self.d, true));
        let mut t = 1.0;
        for _ in 0..12 {
            a = a.at(t, f.plug());
            t += r.magnitude(20e-6, 10e-3);
            a = a.at(t, f.pull());
            t += r.magnitude(20e-6, 10e-3);
        }
        a.all_at(t, self.surface.unplug(self.d, false))
    }

    fn sparks(&self, out: &mut Vec<Attack>) {
        for c in &self.surface.contacts {
            for v in [HARDEST_SPARK / 2.0, -HARDEST_SPARK / 2.0, HARDEST_SPARK, -HARDEST_SPARK] {
                for (when, at) in self.phases() {
                    let sign = if v > 0.0 { "+" } else { "" };
                    let cause = Cause::Spark { contact: c.name.clone(), net: c.net, volts: v };
                    let spark = Injection::Discharge { volts: v, farads: 150e-12, ohms: 330.0 };
                    let a = Attack::new("esd", format!("{sign}{} on {} {when}", volts(v), c.name), cause);
                    // The other spark that reaches as far finds the same diodes the other way round.
                    let a = a.first(v == HARDEST_SPARK && when == "at rest");
                    out.push(a.from(Start::Working(at)).at(0.0, Move::Inject(c.net, spark)));
                }
            }
        }
    }

    fn miswire(&self, out: &mut Vec<Attack>) {
        let fed = |net| self.surface.feeds.iter().any(|f| f.net == net);
        let is_serial = |net| self.surface.serials.iter().any(|s| s.net == net);
        // What a USB plug brings along.
        let in_usb = |net: NetId| self.d.pins_on(net).any(|(r, _)| is_usb(self.d, r.part));
        let plug = rails(self.d).filter(|(net, ..)| in_usb(*net)).map(|(.., v)| v).fold(0.0, f64::max);
        let feet = feet(self.d);
        let neighbours = neighbours(self.d);
        // Before a diode or a fuse the supply is on a net that no source gives volts.
        let supplied = |net: NetId| self.surface.feeds.iter().find(|f| f.net == net).map(|f| f.volts);
        let volts_of = |net: NetId| if net == self.d.ground { Some(0.0) } else { supplied(net).or(self.d.nets[net].volts) };
        // A short of the supply itself is a loss of power, and has its own attacks.
        for c in self.surface.contacts.iter().filter(|c| !fed(c.net)) {
            let mut targets = vec![(self.d.nets[self.d.ground].name.as_str(), 0.0)];
            // Any voltage at the foot of a source is a short of that source, too: it meets no more than
            // what wires and contacts leave of it, and a wire of the lab knows nothing of that.
            let foot = feet.contains(&c.net);
            let feeds = self.surface.feeds.iter().map(|f| (f.net, f.name.as_str(), f.volts));
            let fits = |(net, _, v): &(NetId, &str, f64)| *net != c.net && !foot && (!c.usb || *v <= plug);
            for (_, name, v) in rails(self.d).chain(feeds).filter(fits) {
                // A wire has a voltage and no name.
                if targets.iter().all(|(_, t)| *t != v) {
                    targets.push((name, v));
                }
            }
            for (name, v) in targets {
                let to = if v == 0.0 { name.to_string() } else { format!("{name} ({})", volts(v)) };
                for (how, seconds) in [("for 1s", 1.0), ("for good", self.for_good())] {
                    let a = Attack::new("miswire", format!("{} to {to} {how}", c.name), c.wire(v, true));
                    let beside = |two: &[NetId; 2]| {
                        (two[0] == c.net && volts_of(two[1]) == Some(v)) || (two[1] == c.net && volts_of(two[0]) == Some(v))
                    };
                    let a = a.first(seconds == 1.0 && neighbours.iter().any(beside));
                    // A receiver may stay deaf.
                    let a = a.speaks(is_serial(c.net) && v == 0.0 && seconds == 1.0);
                    out.push(a.hold(0.0, seconds, c.net, v, WIRE_OHMS));
                }
                if v > 0.0 {
                    out.push(self.unpowered(c, &to, v));
                }
            }
        }
    }

    fn exchanged(&self, out: &mut Vec<Attack>) {
        for p in pairs(self.d) {
            for (how, seconds) in [("for 1s", 1.0), ("for good", self.for_good())] {
                let cause = Cause::Exchange { contacts: format!("{} and {}", p.names.0, p.names.1) };
                let a = Attack::new("miswire", format!("{} and {} exchanged {how}", p.names.0, p.names.1), cause);
                let a = a.all_at(0.0, exchange(self.d, &p, true)).all_at(seconds, exchange(self.d, &p, false));
                out.push(Attack { rewires: true, ..a });
            }
        }
    }

    /// The contact gets a voltage while the device has none.
    fn unpowered(&self, c: &Contact, to: &str, v: f64) -> Attack {
        let a = Attack::new("miswire", format!("{} to {to} without supply", c.name), c.wire(v, false)).from(Start::Starting(0.0));
        let a = a.all_at(0.0, self.surface.feeds.iter().map(Feed::pull));
        a.hold(0.0, 1.0, c.net, v, WIRE_OHMS).all_at(1.0, self.surface.feeds.iter().map(Feed::plug))
    }

    fn bus(&self, out: &mut Vec<Attack>) {
        for (w, moments) in self.surface.buses.iter().zip(&self.moments) {
            let lines = [w.sda, w.scl];
            let name = |net: NetId| self.d.nets[net].name.as_str();
            for net in lines {
                for (how, seconds) in [("for 1ms", 1e-3), ("for 30ms", 30e-3), ("for 1s", 1.0), ("for good", self.for_good())] {
                    let a = Attack::new("bus", format!("{} low {how}", name(net)), Cause::Bus { net });
                    let a = a.from(Start::Working(self.busy.unwrap_or(self.idle))).speaks(seconds == 1.0);
                    out.push(a.hold(0.0, seconds, net, 0.0, STRONG_OHMS));
                }
            }
            // From what a filter has to remove to several bits.
            let lengths = [20e-9, 100e-9, 1e-6, 3.0 / w.hertz];
            for (i, m) in moments.iter().enumerate() {
                for (j, net) in lines.into_iter().enumerate() {
                    let seconds = lengths[(i + j * 2 + self.seed as usize) % lengths.len()];
                    let a = Attack::new("bus", format!("{} low for {} at {}", name(net), time(seconds), m.what), Cause::Bus { net });
                    out.push(a.from(Start::Working(m.at)).hold(0.0, seconds, net, 0.0, STRONG_OHMS));
                }
            }
            for i in 1..=2 {
                let a = Attack::new("bus", format!("noise {i} on {}", w.name), Cause::Bus { net: w.sda });
                out.push(self.noise(a.from(Start::Working(self.busy.unwrap_or(self.idle))), &lines, w.hertz));
            }
        }
    }

    /// Short pulses on both lines, some of them in every byte of a transfer.
    fn noise(&self, mut a: Attack, lines: &[NetId], hertz: f64) -> Attack {
        let mut r = self.random(&a.name);
        let mut t = 0.0;
        for _ in 0..NOISE_PULSES {
            t += r.between(1.0, 8.0) / hertz;
            let net = lines[usize::from(r.share() < 0.5)];
            let seconds = r.magnitude(20e-9, 2e-6);
            a = a.hold(t, seconds, net, 0.0, STRONG_OHMS);
            t += seconds;
        }
        a
    }

    fn serial(&self, out: &mut Vec<Attack>) {
        for s in &self.surface.serials {
            let new = |what: &str| Attack::new("serial", format!("{} {what}", s.name), Cause::Serial { terminal: s.name.clone() });
            // And a while for the device to think.
            let takes = |bytes: usize| s.takes(bytes) + 0.05;
            let send = |a: Attack, bytes: Vec<u8>| Attack { length: takes(bytes.len()), ..a.at(0.0, Move::Send(s.part, bytes)) };
            for i in 1..=2 {
                let a = new(&format!("random bytes {i}"));
                let mut r = self.random(&a.name);
                let bytes = (0..1000).map(|_| r.byte()).collect();
                out.push(send(a.speaks(i == 1), bytes));
            }
            out.push(send(new("line without end").speaks(true), vec![b'a'; 4000]));
            out.push(send(new("nothing but zeros"), vec![0; 1000]));
            for factor in [0.5, 4.0] {
                out.push(self.wrong_speed(s, new(&format!("at {:.0} baud", s.baud * factor)), s.baud * factor));
            }
            for (how, seconds) in [("break of one byte", 12.0 / s.baud), ("break of 100ms", 0.1), ("break of 2s", 2.0)] {
                out.push(new(how).speaks(seconds == 0.1).hold(0.0, seconds, s.net, 0.0, WIRE_OHMS));
            }
            for c in &self.commands {
                let word = shown(c);
                let half = c.len().div_ceil(2);
                out.push(send(new(&format!("`{word}` cut after {half}")), c[..half].to_vec()));
                let new = |how: &str| new(&format!("`{word}` {how}")).uses(What::Sends(s.part, c.clone()));
                let line = [c.as_slice(), b"\n"].concat();
                out.push(send(new("40 times"), line.repeat(40)));
                out.push(send(new("10 times without a line end"), c.repeat(10)));
            }
        }
    }

    /// The terminal is pulled out and something else drives the line, bit by bit.
    fn wrong_speed(&self, s: &Serial, mut a: Attack, baud: f64) -> Attack {
        let level = |high: bool| Move::Inject(s.net, Injection::Source { volts: if high { s.volts } else { 0.0 }, ohms: WIRE_OHMS });
        a = a.at(0.0, level(true)).all_at(0.0, s.unplug(self.d, true));
        let mut t = 1e-3;
        // `U` has an edge at every bit.
        let known = self.commands.first().map_or(b"hello".as_slice(), Vec::as_slice);
        for byte in [known, b"\nU*3\r\n"].concat() {
            let bits = (0..8).map(|i| byte >> i & 1 == 1);
            for high in std::iter::once(false).chain(bits).chain([true]) {
                a = a.at(t, level(high));
                t += 1.0 / baud;
            }
        }
        a.all_at(t, s.unplug(self.d, false)).at(t, Move::Inject(s.net, Injection::None))
    }

    fn power_loss(&self, out: &mut Vec<Attack>) {
        for (f, known) in self.surface.feeds.iter().zip(&self.cuts) {
            let cause = || Cause::Supply { feed: f.name.clone() };
            let cut = |a: Attack, seconds: f64| a.at(0.0, f.pull()).at(seconds, f.plug());
            self.cuts_at_work(&f.name, cause(), known, cut, out);
            for (when, at) in self.phases() {
                let a = Attack::new("power-loss", format!("{} {when} for {}", f.name, time(LONG_CUT)), cause());
                out.push(cut(a.from(Start::Working(at)), LONG_CUT));
            }
            // While it starts: at moments spread evenly over the orders of magnitude,
            // and shortly after something has begun.
            let mut starts: Vec<f64> = (0..STARTS).map(|i| 1e-5 * (self.seconds / 1e-5).powf_(i as f64 / STARTS as f64)).collect();
            starts.extend(self.events.iter().map(|t| t + 50e-6));
            starts.sort_by(f64::total_cmp);
            let cuts = [20e-6, 1e-3, 5e-3, 20e-3, 0.1, 0.5];
            for (i, t) in starts.into_iter().enumerate() {
                let (at, seconds) = (time(t), cuts[(i * 5 + self.seed as usize) % cuts.len()]);
                let a = Attack::new("power-loss", format!("{} {at} after power-up for {}", f.name, time(seconds)), cause());
                out.push(cut(a.from(Start::Starting(t)), seconds));
            }
        }
        if let Some(f) = self.surface.feeds.first() {
            let all = |out: bool| self.surface.unplug(self.d, out);
            let cut = |a: Attack, seconds: f64| a.all_at(0.0, all(true)).all_at(seconds, all(false));
            self.cuts_at_work("all cables out", Cause::Supply { feed: f.name.clone() }, &self.blackout, cut, out);
        }
    }

    /// Long enough for the supply to fall to each level, and at the worst moment.
    fn cuts_at_work(&self, name: &str, cause: Cause, known: &Cut, cut: impl Fn(Attack, f64) -> Attack, out: &mut Vec<Attack>) {
        for (when, at) in self.phases() {
            for (i, (net, level, seconds)) in known.falls.iter().enumerate() {
                let a = Attack::new("power-loss", format!("{name} {when} until {net} is at {}", volts(*level)), cause.clone());
                out.push(cut(a.from(Start::Working(at)).speaks(i == known.falls.len() / 2), *seconds));
            }
        }
        if let Some(s) = &known.stop {
            let what = format!("{name} stops {} while it reads from 0x{:02x}", s.mcu, s.address);
            let a = Attack::new("power-loss", what, cause).from(Start::Working(s.at)).speaks(true);
            out.push(cut(a, s.after + REST));
        }
    }

    fn temperature(&self, out: &mut Vec<Attack>) {
        let range = self.d.limits.ambient_c;
        let show = |t: f64| format_si(t, Unit::Celsius);
        let new = |what: String, celsius: f64| {
            let a = Attack::new("temperature", what, Cause::Heat { celsius });
            Attack { hottest: (celsius > range.max).then_some(celsius), ..a }
        };
        for (celsius, owed) in [
            (range.min, During::Everything),
            (range.max, During::Everything),
            (range.min - BEYOND, During::Nothing),
            (range.max + BEYOND, During::Nothing),
        ] {
            let a = new(format!("start and work at {}", show(celsius)), celsius).owes(owed).from(Start::Starting(0.0));
            out.push(a.at(self.seconds, Move::Ambient { celsius: ROOM, over: 0.0 }));
        }
        for (from, to) in [(range.min, range.max), (range.max, range.min)] {
            let a = new(format!("jump from {} to {}", show(from), show(to)), from).owes(During::Everything);
            let half = self.seconds / 2.0;
            out.push(a.at(half, Move::Ambient { celsius: to, over: 1.0 }).at(self.seconds, Move::Ambient { celsius: ROOM, over: 0.0 }));
        }
    }

    fn operator(&self, out: &mut Vec<Attack>) {
        for b in &self.surface.buttons {
            let press = |value: f64| Move::Set { part: b.part, stimulus: b.press.clone(), value, over: 0.0 };
            let new = |what: &str| {
                let a = Attack::new("operator", format!("{} {what}", b.name), Cause::Finger { button: b.name.clone() });
                a.uses(What::Turns(b.part, b.press.clone()))
            };
            out.push(new("pressed for good").speaks(true).at(0.0, press(1.0)).at(self.for_good(), press(0.0)));
            let mut a = new("hammered").speaks(true);
            let mut r = self.random(&a.name);
            let mut t = 0.0;
            for _ in 0..40 {
                a = a.at(t, press(1.0));
                t += r.between(15e-3, 60e-3);
                a = a.at(t, press(0.0));
                t += r.between(15e-3, 60e-3);
            }
            out.push(a);
            let a = new("held during power-up").from(Start::Starting(0.0));
            out.push(a.at(0.0, press(1.0)).at(self.seconds, press(0.0)));
            // Only a scenario that presses the button shows what its bounces do.
            let measure = self.pressed.iter().find(|(part, ..)| *part == b.part);
            if let (Some((name, range)), Some((_, measure, seconds))) = (&b.bounce, measure) {
                let set = |value: f64| Move::Set { part: b.part, stimulus: name.clone(), value, over: 0.0 };
                let usual = self.surface.knobs.iter().find(|k| (k.part, &k.stimulus) == (b.part, name)).map_or(range.min, |k| k.default);
                // The package says that contacts do this: it is no attack but everyday use.
                // Every length is another pattern, and not every pattern meets the firmware
                // when it looks.
                for share in [1.0, 0.7, 0.5] {
                    let limit = range.max * share;
                    let a = new(&format!("bounces for {}", time(limit))).owes(During::Everything).from(Start::Starting(0.0));
                    out.push(Attack { measure: Some(measure.clone()), ..a.at(0.0, set(limit)).at(*seconds, set(usual)) });
                }
            }
        }
    }

    fn tolerance(&self, out: &mut Vec<Attack>) {
        let chips: Vec<_> = self.surface.knobs.iter().filter(|k| k.differs).collect();
        let set = |mut a: Attack, mut share: Box<dyn FnMut(PartClass) -> f64 + '_>| {
            let at = |r: Range, s: f64| r.min + (r.max - r.min) * s;
            for x in &self.surface.spreads {
                let value = at(x.value, share(self.d.def(x.part).class));
                a = a.at(0.0, Move::Param { part: x.part, element: x.element.clone(), param: x.param.clone(), value });
            }
            for k in &chips {
                a = a.at(
                    0.0,
                    Move::Set { part: k.part, stimulus: k.stimulus.clone(), value: at(k.range, share(PartClass::Mcu)), over: 0.0 },
                );
            }
            for f in &self.surface.feeds {
                a = a.volts(0.0, f, at(f.range(), share(PartClass::Harness)));
            }
            a
        };
        let new = |what: String| {
            let a = Attack::new("tolerance", what, Cause::Pieces).from(Start::Starting(0.0)).owes(During::Everything);
            Attack { length: self.seconds, lasts: true, ..a }
        };
        // Every corner of: resistors, capacitors, chips and their supply.
        for corner in 0..16u32 {
            let bit = |i: u32| f64::from(corner >> i & 1);
            let low_high = |i: u32| if corner >> i & 1 == 1 { "high" } else { "low" };
            let name = format!("resistors {} capacitors {} chips {} supply {}", low_high(0), low_high(1), low_high(2), low_high(3));
            let pick = move |c: PartClass| match c {
                PartClass::Resistor | PartClass::Fuse => bit(0),
                PartClass::Capacitor => bit(1),
                PartClass::Harness => bit(3),
                _ => bit(2),
            };
            let ends = corner == 0 || corner == 15;
            let also = if ends { self.played.clone() } else { Vec::new() };
            out.push(set(Attack { also, ..new(name).speaks(ends) }, Box::new(pick)));
        }
        // Two that both lie at one end may make up for each other.
        let pieces: Vec<&Knob> = self.pieces().collect();
        for (word, share) in [("low", 0.0), ("high", 1.0)].into_iter().filter(|_| pieces.len() > 1) {
            let a = Attack { also: self.lookers.clone(), ..new(format!("every piece {word}")) };
            let set = |k: &&Knob| {
                let value = k.range.min + (k.range.max - k.range.min) * share;
                (0.0, Move::Set { part: k.part, stimulus: k.stimulus.clone(), value, over: 0.0 })
            };
            out.push(Attack { moves: pieces.iter().map(set).collect(), ..a });
        }
        for i in 1..=DEVICES {
            let also = if i <= WHOLE_DEVICES { self.played.clone() } else { Vec::new() };
            let a = Attack { also, ..new(format!("device {i}")) };
            let mut r = self.random(&a.name);
            out.push(set(a, Box::new(move |_| r.share())));
        }
    }

    /// What the device owes while this knob is turned.
    fn owed(&self, k: &Knob) -> During {
        let def = self.d.def(k.part);
        let class = handled(self.d, k.part);
        let is_plug = class == PartClass::Harness && k.stimulus == CONNECTED;
        match class {
            _ if k.differs => During::Everything,
            _ if is_plug || def.stimuli.iter().any(|s| s.name == k.stimulus && s.passing) => During::Nothing,
            // Either way round.
            PartClass::Harness if is_usb(self.d, k.part) => During::Everything,
            // A load may be told to take more than anybody promised.
            PartClass::Harness if matches!(k.unit, Unit::Ampere | Unit::Volt | Unit::Ohm | Unit::Watt) => During::Nothing,
            // What the device is told by the world, or what pulls at its shafts, it need not hold against.
            class if is_told_by_the_world(class) => During::Calm,
            _ => During::Everything,
        }
    }

    /// Whether the source says that one piece differs from the next in this.
    pub fn is_of_a_piece(&self, k: &Knob) -> bool {
        self.d.def(k.part).stimuli.iter().any(|s| s.name == k.stimulus && s.differs)
    }

    /// What pieces of the world differ in.
    pub fn pieces(&self) -> impl Iterator<Item = &Knob> {
        self.others().filter(|k| self.is_of_a_piece(k))
    }

    /// Those that have no attacks of their own.
    fn others(&self) -> impl Iterator<Item = &Knob> {
        let is_feed = |k: &Knob| {
            let turns = |f: &Feed| k.stimulus == TURNED && (f.contact.is_some() || f.cells) && !f.usb;
            self.surface.feeds.iter().any(|f| f.part == k.part && (f.knob.as_ref() == Some(&k.stimulus) || turns(f)))
        };
        let is_finger = |k: &Knob| {
            let bounces = |b: &Button| b.bounce.as_ref().is_some_and(|(n, _)| *n == k.stimulus);
            self.surface.buttons.iter().any(|b| b.part == k.part && (b.press == k.stimulus || bounces(b)))
        };
        self.surface.knobs.iter().filter(move |k| !is_feed(k) && !is_finger(k) && k.range.min != k.range.max)
    }

    /// What the world tells the device.
    pub fn told(&self) -> impl Iterator<Item = &Knob> {
        self.others().filter(|k| self.owed(k) == During::Calm)
    }

    fn stimulus(&self, out: &mut Vec<Attack>) {
        for k in self.others() {
            let set = |value: f64, over: f64| Move::Set { part: k.part, stimulus: k.stimulus.clone(), value, over };
            let new = |what: String| {
                let a = Attack::new("stimulus", format!("{} {what}", k.name), Cause::Knob { name: k.name.clone(), part: k.part });
                a.uses(What::Turns(k.part, k.stimulus.clone()))
            };
            let owed = self.owed(k);
            // How a piece differs from others is so from its first moment to its last.
            let lasts = owed == During::Everything;
            let (measure, seconds) = match self.shown_by(k) {
                Some(sc) if owed == During::Calm => (Some(sc.name.clone()), sc.duration),
                _ => (None, self.seconds),
            };
            for value in [k.range.min, k.range.max].into_iter().filter(|v| *v != k.default) {
                let a = new(format!("at {}", format_si(value, k.unit))).owes(owed).at(0.0, set(value, 0.0));
                let also = if self.is_of_a_piece(k) { self.lookers.clone() } else { Vec::new() };
                let a = Attack { measure: measure.clone(), also, unwatched: self.is_unwatched(k), ..a };
                out.push(match lasts {
                    true => Attack { length: self.seconds, lasts, ..a.from(Start::Starting(0.0)) },
                    false => a.at(seconds, set(k.default, 0.0)),
                });
            }
            if self.d.def(k.part).class == PartClass::Sensor && !k.differs {
                let a = Attack { measure, unwatched: self.is_unwatched(k), ..new("from end to end".into()).owes(During::Calm) };
                out.push(a.at(0.0, set(k.range.min, 0.1)).at(0.5, set(k.range.max, 2.0)).at(3.0, set(k.default, 0.0)));
            }
        }
    }
}

/// A name stands for one attack.
fn unambiguous(all: &mut [Attack]) {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for a in all {
        let count = seen.entry(a.name.clone()).or_default();
        *count += 1;
        if *count > 1 {
            a.name = format!("{} ({count})", a.name);
        }
    }
}

/// Bytes in a name, which has to survive between the quotes of a shell.
pub fn shown(bytes: &[u8]) -> String {
    let harmless = |c: char| if c.is_ascii_graphic() && !"'`\"\\$!".contains(c) || c == ' ' { c } else { '.' };
    String::from_utf8_lossy(bytes).chars().map(harmless).collect()
}

/// From a supply that has another voltage to the plug that goes in, s.
const PLUGS: f64 = 1e-3;

/// Volts of a contact discharge at the highest level of IEC 61000-4-2.
pub const HARDEST_SPARK: f64 = 8e3;
/// Seconds for a supply to come or go when it does so slowly.
const SLOWLY: f64 = 2.0;
/// USB Type-C allows 250 mV in the ground and 500 mV in VBUS at 3 A.
const USB_CABLE_OHMS: f64 = 0.25;
/// A cable and the capacitors of a device have calmed down.
const SWINGS: f64 = 0.02;
/// Empties a capacitor of 1000 uF in 0.05 s.
const EMPTIES_OHMS: f64 = 10.0;
const RIPPLE_PERIODS: f64 = 2000.0;
/// Stronger than any driver on the board, and still nothing that a chip drives
/// against at more than its rating: only low levels are forced on open drains.
pub const STRONG_OHMS: f64 = 10.0;
const NOISE_PULSES: usize = 60;
pub const LONG_CUT: f64 = 1.0;
/// The supply comes back so soon after a processor stopped: other parts have not
/// noticed anything.
const REST: f64 = 0.2e-3;
/// Moments of the start at which power is cut.
const STARTS: usize = 16;
/// Random devices.
const DEVICES: usize = 24;
/// So many of them are played through all scenarios that are not long.
const WHOLE_DEVICES: usize = 2;
/// Degrees outside the limits that a device survives, even if it does not work.
pub const BEYOND: f64 = 10.0;
pub const ROOM: f64 = 25.0;

/// The supply moves in a straight line, or in steps where the source has no knob.
fn ramp(a: Attack, f: &Feed, from: f64, to: f64, start: f64, over: f64) -> Attack {
    if f.knob.is_some() {
        return f.volts(start, to, over).into_iter().fold(a, |a, (at, m)| a.at(at, m)).volts(start + over, f, to);
    }
    const STEPS: usize = 200;
    (1..=STEPS).fold(a, |a, i| {
        let share = i as f64 / STEPS as f64;
        a.volts(start + over * share, f, from + (to - from) * share)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stand_for_one_attack_each() {
        let mut all = ["a", "b", "a", "a"].map(|n| Attack::new("serial", n, Cause::Pieces));
        unambiguous(&mut all);
        assert_eq!(all.map(|a| a.name), ["serial a", "serial b", "serial a (2)", "serial a (3)"]);
        assert_eq!(shown(b"set 'x' \x07$1"), "set .x. ..1");
    }
}
