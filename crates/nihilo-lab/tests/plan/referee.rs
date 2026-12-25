//! A second opinion on what the test finds. The damage is done to source text, not
//! to a design, and the plan is followed by a judge that shares nothing with the
//! simulated jig but the simulator below it.

use nihilo_ir::*;
use nihilo_lang::{Package, Project, compile};
use nihilo_native::{Firmware, Injection, Session, SessionOptions, build_with};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write;

const BLOB: &str = "package \"1.0.0\"\nbrief \"Solder where none should be\"\npart Blob {\n class harness\n brief \"A blob\"\n \
                    pin 1 A passive\n pin 2 B passive\n through A B\n model { resistor r A B ohms 0.05ohm }\n}\n";

/// The board with everything the compiler added, as one flat source without any
/// module or function, and with one mistake in it.
pub fn source(d: &Design, plan: &TestPlan, fault: Option<Fault>) -> String {
    let serial = plan.serial;
    let mut nets: Vec<Vec<Option<NetId>>> = d.parts.iter().map(|p| p.pins.clone()).collect();
    let mut solder = Vec::new();
    match fault {
        Some(Fault::Missing { part }) => nets[part].fill(None),
        Some(Fault::Open { pin }) => nets[pin.part][pin.pin] = None,
        Some(Fault::Reversed { part }) => {
            let old = nets[part].clone();
            nets[part].fill(None);
            for (pin, to) in half_turn(d.footprint(part).name.as_str(), d.def(part).pins.len()) {
                nets[part][pin] = to.and_then(|t| old[t]);
            }
        }
        Some(Fault::Bridge { a, b }) => solder = vec![a, b],
        None => {}
    }
    // What a plug leads out of the socket leads there from a contact that is not soldered, too.
    let loose = |r: PinRef| format!("loose{}x{}", r.part, r.pin);
    let contacts = plan.plugs.iter().flat_map(|plug| (0..d.parts[plug.part].pins.len()).map(|pin| PinRef { part: plug.part, pin }));
    let ends: Vec<PinRef> = contacts.filter(|r| nets[r.part][r.pin].is_none()).collect();
    let touched = |net: NetId| {
        let wire = plan.plugs.iter().find_map(|plug| Some((plug.part, plug.wires.iter().find(|w| w.1 == net)?.0)));
        wire.map(|(part, pin)| PinRef { part, pin }).filter(|r| ends.contains(r)).map_or(format!("n{net}"), loose)
    };
    let mut s = String::from("use test/blob\nuse world/terminal\n");
    let mut packages: Vec<&str> = d.real_parts().map(|(id, _)| d.def(id).package.as_str()).collect();
    packages.sort();
    packages.dedup();
    packages.iter().for_each(|p| writeln!(s, "use {p}").unwrap());
    writeln!(s, "device Copy {{\n brief \"flat\"").unwrap();
    for (i, n) in d.nets.iter().enumerate() {
        let kind = match (n.kind, n.volts) {
            (NetKind::Ground, _) => " ground".to_string(),
            (NetKind::Power, Some(v)) => format!(" {v}V"),
            _ => String::new(),
        };
        writeln!(s, " net n{i}{kind}").unwrap();
    }
    ends.iter().for_each(|r| writeln!(s, " net {}", loose(*r)).unwrap());
    // A chip that nothing leads to is as good as none, and firmware needs one.
    let there = |id: PartId| {
        nets[id].iter().any(Option::is_some) || solder.iter().any(|r| r.part == id) || ends.iter().any(|r| r.part == id) || d.is_mcu(id)
    };
    for (id, _) in d.real_parts().filter(|(id, _)| there(*id)) {
        writeln!(s, " p{id}: {}{}", d.def(id).name, arguments(d, id)).unwrap();
        for (pin, net) in nets[id].iter().enumerate() {
            if let Some(net) = net {
                writeln!(s, " p{id}.{} -- n{net}", d.def(id).pins[pin].name).unwrap();
            } else if ends.contains(&PinRef { part: id, pin }) {
                writeln!(s, " p{id}.{} -- {}", d.def(id).pins[pin].name, loose(PinRef { part: id, pin })).unwrap();
            }
        }
    }
    writeln!(s, " harness {{").unwrap();
    if let [a, b] = solder[..] {
        let pin = |r: PinRef| format!("p{}.{}", r.part, d.def(r.part).pins[r.pin].name);
        writeln!(s, "  {} -- blob: Blob -- {}", pin(a), pin(b)).unwrap();
    }
    if let Some(port) = serial {
        writeln!(s, "  term: Terminal({}baud)\n  term.RX -- {}\n  term.GND -- n{}", port.baud, touched(port.tx), d.ground).unwrap();
        port.rx.iter().for_each(|rx| writeln!(s, "  term.TX -- {}", touched(*rx)).unwrap());
    }
    writeln!(s, " }}\n board {{ size 100mm x 100mm; test-points none }}\n}}").unwrap();
    s
}

fn arguments(d: &Design, id: PartId) -> String {
    let p = &d.parts[id];
    let mpn = &p.source.mpn;
    match (d.def(id).class, p.value) {
        (PartClass::Resistor, Some(v)) => format!("({}, mpn: \"{mpn}\")", v.value),
        (PartClass::Capacitor, Some(v)) => format!("({:e}F, mpn: \"{mpn}\")", v.value),
        (PartClass::Led, _) => format!("({})", p.options["color"]),
        _ => String::new(),
    }
}

/// Which pin's pad each pin stands on after half a turn, pins counted from 0.
fn half_turn(footprint: &str, pins: usize) -> Vec<(usize, Option<usize>)> {
    let table: &[(usize, Option<usize>)] = match footprint {
        // Leads 1 2 3 on one side, 4 5 on the other: 1 lands on 4, 3 on 5, 2 on nothing.
        "SOT-23-5" | "SOT-23-5-TI" => &[(0, Some(3)), (1, None), (2, Some(4)), (3, Some(0)), (4, Some(2))],
        // Two leads on one side, one on the other: each comes to lie between two pads.
        "SOT-23" => &[(0, None), (1, None), (2, None)],
        "DFN-4-1.5" => &[(0, Some(2)), (1, Some(3)), (2, Some(0)), (3, Some(1))],
        // A row, or a square with one lead in each corner.
        "OLED-0.96-4P" => &[(0, Some(3)), (1, Some(2)), (2, Some(1)), (3, Some(0))],
        "BUZZER-8530" | "WS2812B" => &[(0, Some(2)), (1, Some(3)), (2, Some(0)), (3, Some(1))],
        "TSSOP-20" => return (0..20).map(|n| (n, Some((n + 10) % 20))).collect(),
        _ if pins == 2 => &[(0, Some(1)), (1, Some(0))],
        other => panic!("nobody has written down what half a turn does to {other} with {pins} pins"),
    };
    table.to_vec()
}

/// The package of a chip that this fault cuts off from its supply or from ground.
/// It stays off, whatever comes in through its signals.
fn cut_off(d: &Design, fault: Option<Fault>) -> Option<&str> {
    let part = match fault? {
        Fault::Reversed { part } => part,
        Fault::Open { pin } if ["VDD", "VCC", "VSS", "GND"].contains(&d.def(pin.part).pins[pin.pin].name.as_str()) => pin.part,
        _ => return None,
    };
    let package = d.def(part).package.as_str();
    if d.def(part).behavior.as_ref().is_none_or(|b| b.supply.is_none()) {
        return None;
    }
    assert_eq!(d.real_parts().filter(|(id, _)| d.def(*id).package == package).count(), 1, "{package} is there more than once");
    Some(package)
}

/// The standard packages without their demands: the compiler must not repair what
/// was damaged. `off` never starts to work.
fn undemanding(p: &Project, off: Option<&str>) -> Project {
    let mut p = p.clone();
    let paths: Vec<String> = p.registry.paths().map(str::to_string).collect();
    for path in paths {
        let mut package = p.registry.get(&path).unwrap().clone();
        let text = package.text("package.nhl").unwrap();
        let mut without: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("need ")).collect();
        let idle;
        if let Some(line) = without.iter_mut().find(|l| off == Some(path.as_str()) && l.trim_start().starts_with("behavior ")) {
            idle = format!("{} on 900V off 800V }}", line.split_once(" on ").expect("a chip has a supply").0);
            *line = &idle;
        }
        let text = without.join("\n").replace(" required", "");
        package.files.insert("package.nhl".into(), Cow::Owned(text.into_bytes()));
        p.registry.insert(package);
    }
    let files = BTreeMap::from([("package.nhl".to_string(), Cow::Borrowed(BLOB.as_bytes()))]);
    p.registry.insert(Package { path: "test/blob".into(), files });
    p
}

/// The first step that the damaged board fails.
pub fn judge(p: &Project, d: &Design, plan: &TestPlan, f: &[Firmware], fault: Option<Fault>) -> Option<usize> {
    let mut p = undemanding(p, cut_off(d, fault));
    let text = source(d, plan, fault);
    p.overlay.insert(p.manifest.device.hardware.clone(), text.clone());
    let compiled = compile(&p);
    let copy = compiled.design.unwrap_or_else(|| panic!("{:?}\n{text}", compiled.diags));
    let added: Vec<&str> = copy.parts.iter().filter(|p| p.inferred.is_some()).map(|p| p.path.as_str()).collect();
    assert!(added.is_empty(), "the compiler repaired the board: {added:?}");
    // The parts of the copy have numbers of their own.
    let chip = |of_the_good_one: PartId| copy.part_by_path(&format!("p{of_the_good_one}")).unwrap();
    let firmware: Vec<Firmware> = f.iter().map(|f| Firmware { chip: chip(f.chip), ..f.clone() }).collect();
    let image = build_with(&p, &copy, &firmware).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let s = Session::start(&image, &copy, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    let mut judge = Judge { s, d: &copy, plugs: &plan.plugs, fault, amps: None, limit: 0.0, read: 0 };
    if copy.mcus().next().is_some() {
        judge.s.hold_core(None, true).unwrap();
    }
    if let Some(t) = copy.part_by_path("term") {
        judge.s.stimulus(None, t, "connected", 0.0, 0.0).unwrap();
    }
    let rest = judge.s.snapshot().unwrap();
    plan.steps.iter().position(|step| {
        if still(&step.action) {
            judge.s.restore(&rest).unwrap();
        } else if judge.amps.is_none() {
            judge.s.restore(&rest).unwrap();
            judge.amps = Some(0.0);
        }
        !judge.passes(&step.action)
    })
}

/// What is done to a board without power.
pub fn still(a: &TestAction) -> bool {
    use TestAction::*;
    if let Operator { acts, sees, .. } = a {
        return acts.is_empty() && sees.is_empty();
    }
    matches!(a, MeasureOhms { .. } | MeasureFarads { .. } | MeasurePlugs { .. } | MeasureDrop { .. })
}

struct Judge<'a> {
    s: Session,
    d: &'a Design,
    plugs: &'a [JigPlug],
    fault: Option<Fault>,
    /// Supply current of the last look, once the board has power.
    amps: Option<f64>,
    limit: f64,
    read: usize,
}

impl Judge<'_> {
    fn net(&self, of_the_good_one: NetId) -> NetId {
        let wires = self.plugs.iter().flat_map(|plug| plug.wires.iter().map(|w| (PinRef { part: plug.part, pin: w.0 }, w.1)));
        let wire = wires.into_iter().find(|w| w.1 == of_the_good_one);
        wire.map_or_else(|| self.d.net_by_name(&format!("n{of_the_good_one}")).unwrap(), |w| self.contact(w.0))
    }
    fn contact(&self, of_the_good_one: PinRef) -> NetId {
        self.d.parts[self.part(of_the_good_one.part).unwrap()].pins[of_the_good_one.pin].unwrap()
    }
    fn part(&self, of_the_good_one: PartId) -> Option<PartId> {
        self.d.part_by_path(&format!("p{of_the_good_one}"))
    }
    fn wait(&mut self, seconds: f64) {
        self.s.run_until(self.s.now() + seconds).unwrap();
    }
    /// Everything on average over `seconds`.
    fn watch(&mut self, seconds: f64) -> NodeReport {
        self.s.reset_stats().unwrap();
        self.wait(seconds);
        self.s.report().unwrap().remove(0)
    }
    fn feed(&mut self, net: NetId, volts: f64, ohms: f64) {
        self.s.inject(None, net, Injection::Source { volts, ohms }).unwrap();
    }
    fn heard(&mut self) -> String {
        self.s.report().unwrap().remove(0).consoles.remove("term").unwrap_or_default()
    }

    /// Ohms between these nets, held together, and another one.
    fn meter(&mut self, from: &[NetId], to: NetId, seconds: f64, min: f64, max: f64) -> bool {
        if from.contains(&to) {
            return min <= 0.0;
        }
        // Ground is where all volts are counted from, so the other lead goes there.
        let (from, to) = if from == [self.d.ground] { (&[to][..], self.d.ground) } else { (from, to) };
        if to != self.d.ground {
            self.feed(to, 0.0, 0.0);
        }
        let mut from = from.to_vec();
        from.sort_unstable();
        from.dedup();
        from.iter().for_each(|net| self.feed(*net, 0.2, 1000.0));
        self.wait(seconds);
        let siemens = |v: f64| (0.2 - v).max(1e-12) / 1000.0 / v.max(1e-12);
        let ohms = 1.0 / from.iter().map(|net| siemens(self.s.volts(0, *net).unwrap())).sum::<f64>();
        // A meter shows no number at all beyond some megohms.
        if ohms > 5e6 { max >= OPEN_OHMS } else { (min..=max).contains(&ohms) }
    }

    fn passes(&mut self, action: &TestAction) -> bool {
        let within = |v: f64, min: f64, max: f64| (min..=max).contains(&v);
        match action {
            TestAction::MeasureOhms { from, to, min, max, after_seconds, held } => {
                let nets = if self.net(*from) == self.d.ground { (*to, *from) } else { (*from, *to) };
                let (from, to) = (self.net(nets.0), self.net(nets.1));
                if let Some(button) = held.and_then(|b| self.part(b)) {
                    self.s.stimulus(None, button, "pressed", 1.0, 0.0).unwrap();
                }
                self.meter(&[from], to, after_seconds.max(1.5), *min, *max)
            }
            TestAction::MeasurePlugs { contacts, to, min, max } => {
                let from: Vec<NetId> = contacts.iter().map(|r| self.contact(*r)).collect();
                let to = to.map_or(self.d.ground, |r| self.contact(r));
                self.meter(&from, to, 1.5, *min, *max)
            }
            TestAction::MeasureDrop { net, min, max } => {
                let net = self.net(*net);
                self.feed(net, -2.8, 2200.0);
                self.wait(1.5);
                within(-self.s.volts(0, net).unwrap(), *min, *max)
            }
            TestAction::MeasureFarads { net, min, max } => {
                let net = self.net(*net);
                self.feed(net, 0.2, 1000.0);
                let (mut curve, mut step) = (vec![(0.0, 0.0)], 1e-6);
                while curve.last().unwrap().0 < 1.0 {
                    self.wait(step);
                    curve.push((curve.last().unwrap().0 + step, self.s.volts(0, net).unwrap()));
                    step = (step * 1.1).min(0.01);
                }
                // What has gone in, less what leaks through the board, per volt at the end. Waiting for half
                // the voltage would miss a capacitor behind a resistor like the one of the source.
                let end = curve.last().unwrap().1;
                let stays = |v: f64| (0.2 - v) / 1000.0 - (0.2 - end) / 1000.0 * v / end.max(1e-12);
                let charge: f64 = curve.windows(2).map(|w| (stays(w[0].1) + stays(w[1].1)) / 2.0 * (w[1].0 - w[0].0)).sum();
                within(charge / end.max(1e-12), *min, *max)
            }
            TestAction::Power { net, volts, limit_amps } => {
                let net = self.net(*net);
                self.limit += limit_amps;
                if let Some(t) = self.d.part_by_path("term") {
                    self.s.stimulus(None, t, "connected", 1.0, 0.0).unwrap();
                }
                // As much as the limit lets through, corrected every 20 us.
                for _ in 0..5000 {
                    let missing = volts - self.s.volts(0, net).unwrap();
                    self.feed(net, *volts, (missing / limit_amps).max(0.1));
                    if missing / limit_amps < 0.1 {
                        return true;
                    }
                    self.wait(20e-6);
                }
                false
            }
            TestAction::MeasureVolts { net, min, max } => {
                let net = self.net(*net);
                let r = self.watch(0.5);
                r.supply.avg_amps <= self.limit && within(r.nets[net].avg_volts, *min, *max)
            }
            TestAction::MeasureSupplyAmps { min, max } => {
                let amps = self.watch(0.5).supply.avg_amps;
                amps <= self.limit && within(amps, *min, *max)
            }
            TestAction::Flash { net, clock, .. } => self.flash(self.net(*net), clock.map(|c| self.net(c))),
            TestAction::Expect { text, within_seconds, numbers, never } => {
                let end = self.s.now() + within_seconds;
                loop {
                    self.wait(0.01);
                    let all = self.heard();
                    if never.iter().any(|n| all.contains(n.as_str())) {
                        return false;
                    }
                    if let Some((found, len)) = read(text, &all[self.read..]) {
                        self.read += len;
                        return numbers.is_empty() || found.iter().zip(numbers).all(|(v, r)| r.contains(*v));
                    }
                    if self.s.now() > end {
                        return false;
                    }
                }
            }
            TestAction::Send { text, .. } => {
                let t = self.d.part_by_path("term").unwrap();
                self.s.send(None, t, format!("{text}\n").as_bytes()).unwrap();
                true
            }
            TestAction::Operator { acts, sees, fitted, .. } => {
                // Nobody needs a simulator to see a hole where a part should be.
                if fitted.iter().any(|p| self.fault == Some(Fault::Missing { part: *p })) {
                    return false;
                }
                let start = self.s.snapshot().unwrap();
                let fine = sees.iter().all(|e| {
                    self.s.restore(&start).unwrap();
                    self.sees(acts, e)
                });
                self.s.restore(&start).unwrap();
                self.act(acts);
                let end = sees.iter().map(|e| times(e).1).fold(0.1, f64::max);
                fine && self.watch(end).supply.avg_amps <= self.limit
            }
        }
    }

    /// The chip has its supply, and the tool can pull each line down and let it up while it holds the
    /// other one the other way.
    fn flash(&mut self, net: NetId, clock: Option<NetId>) -> bool {
        self.wait(1e-3);
        let Some(mcu) = self.d.mcus().next() else { return false };
        let pin = |name: &str| self.d.net_of(mcu, name);
        // As the packages of the two chips have them.
        let (names, limit): ([&str; 4], f64) =
            if clock.is_some() { (["VDD_24", "VSS_23", "PA13", "PA14"], 1.71) } else { (["VDD", "VSS", "PD1", "PD1"], 2.7) };
        let [Some(vdd), Some(vss), Some(data), Some(beat)] = names.map(pin) else { return false };
        let vdd = self.s.volts(0, vdd).unwrap();
        if vss != self.d.ground || data != net || beat != clock.unwrap_or(net) || vdd < limit {
            return false;
        }
        let mut good = true;
        for (line, other) in [(net, clock), (beat, clock.map(|_| net))] {
            let mut read = |volts: f64, ohms: f64| {
                if let Some(other) = other {
                    self.feed(other, vdd - volts, 50.0);
                }
                self.feed(line, volts, ohms);
                self.wait(3e-6);
                self.s.volts(0, line).unwrap()
            };
            let (low, high) = (read(0.0, 50.0), read(vdd, 1000.0));
            good &= low < 0.3 * vdd && high > 0.7 * vdd;
            for net in std::iter::once(line).chain(other) {
                self.s.inject(None, net, Injection::None).unwrap();
            }
        }
        self.s.hold_core(None, false).unwrap();
        good
    }

    /// Does all acts at once: in the plan they start together.
    fn act(&mut self, acts: &[(f64, Action)]) {
        for (at, a) in acts {
            assert_eq!(*at, 0.0);
            match a {
                Action::Set { part, stimulus, value, over } => {
                    if let Some(p) = self.part(*part) {
                        self.s.stimulus(None, p, stimulus, *value, *over).unwrap();
                    }
                }
                Action::Pulse { part, stimulus, value, hold } => {
                    if let Some(p) = self.part(*part) {
                        self.s.pulse(None, p, stimulus, *value, *hold).unwrap();
                    }
                }
                other => panic!("no plan does {other:?}"),
            }
        }
    }

    fn sees(&mut self, acts: &[(f64, Action)], e: &Expectation) -> bool {
        self.act(acts);
        let (from, to) = times(e);
        self.wait(from.max(1e-6));
        let r = self.watch(to - from);
        match e {
            // A part that is missing takes nothing.
            Expectation::Amps { part, range, .. } => range.contains(self.part(*part).map_or(0.0, |p| r.parts[p].avg_amps)),
            Expectation::Frequency { net, range, .. } => {
                let edges = self.net(*net);
                range.contains(r.nets[edges].edges as f64 / 2.0 / (to - from))
            }
            Expectation::Lit { part, range, .. } => {
                let frame = self.part(*part).and_then(|p| r.frames.iter().rev().find(|f| f.part == p));
                let pixels = frame.and_then(|f| Some(f.bytes()?.chunks(f.channels.into()).filter(|p| p.iter().any(|c| *c > 0)).count()));
                range.contains(pixels.unwrap_or(0) as f64)
            }
            other => panic!("no plan looks at {other:?}"),
        }
    }
}

fn times(e: &Expectation) -> (f64, f64) {
    match e {
        Expectation::Amps { from, to, .. } | Expectation::Frequency { from, to, .. } => (*from, *to),
        Expectation::Lit { by, .. } => (0.0, by.unwrap_or(2.0)),
        other => panic!("no plan looks at {other:?}"),
    }
}

/// Numbers of the first line that has the text, and where that line ends.
fn read(text: &str, heard: &str) -> Option<(Vec<f64>, usize)> {
    let pieces: Vec<&str> = text.split("{}").collect();
    let mut start = 0;
    for line in heard.split_inclusive('\n') {
        start += line.len();
        if !line.ends_with('\n') {
            break;
        }
        for (at, _) in line.match_indices(pieces[0]) {
            let mut rest = &line[at + pieces[0].len()..];
            let mut numbers = Vec::new();
            for piece in &pieces[1..] {
                let len = rest.find(|c: char| !c.is_ascii_digit() && c != '-' && c != '.').unwrap_or(rest.len());
                let Ok(v) = rest[..len].parse() else { break };
                if !rest[len..].starts_with(piece) {
                    break;
                }
                numbers.push(v);
                rest = &rest[len + piece.len()..];
            }
            if numbers.len() + 1 == pieces.len() {
                return Some((numbers, start));
            }
        }
    }
    None
}
