//! How a device shows that it works: by keeping the promises of a scenario that
//! begins while it is already at work.

use super::acts::{What, acts_of};
use super::attack::{CONNECTED, Move};
use super::bench::Run;
use super::device::{Feed, at_start, untouched};
use super::said::Said;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::RunOptions;

/// Numbers in a text may differ by this from piece to piece.
pub const NUMBERS: f64 = 0.05;
/// The scenario begins so many seconds later in each reference run. A promise that
/// only holds when it begins at the right moment proves nothing.
pub const OFFSETS: [f64; 4] = [0.0, 0.137, 0.529, 0.863];

/// Whether a device says something by itself now and then is listened to for as long as the scenario takes, but at least and at most so long, s.
const LISTENS: [f64; 2] = [60.0, 300.0];

/// A scenario that can begin again and again.
#[derive(Clone, Debug)]
pub struct Proof {
    /// Without what it does to the supply: that would help a device that is stuck.
    pub scenario: Scenario,
    /// It does something to the supply, and may not hold what it promises without.
    pub cut_short: bool,
    /// Something of that happens while it runs, or lets the device begin without that supply.
    trimmed: bool,
    /// Feeds that it plugs in or takes away while another one keeps the device at work.
    pub moves: Vec<PartId>,
    /// Supplies that have to be there whatever the device measures.
    stay: Vec<NetId>,
    /// What the scenario needs to find, whatever came before.
    rest: Vec<(PartId, String, f64)>,
    /// What it changes, as it was when nobody had touched it.
    before: Vec<(PartId, String, f64)>,
    /// How well a device that nobody disturbs keeps the promises, in the order of the
    /// report: one that has just started, and one at work.
    pub first: Vec<Held>,
    pub again: Vec<Held>,
    /// What was measured for each promise on a device at work that nobody disturbs, once for each run.
    pub usual: Vec<Vec<String>>,
    /// What it said meanwhile, and right after power-up.
    pub says: Said,
    /// The lowest and the highest voltage that each supply had meanwhile.
    pub rails: Vec<(NetId, Range)>,
    /// Promises broken right after power-up without any attack, and what was seen.
    pub broken: Vec<(String, String)>,
}

/// A voltage that rises by this share of what the supply rises by follows it.
const FOLLOWS: f64 = 0.8;

/// How well a promise is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Held {
    No,
    /// The words come, but with other numbers: the device counts something.
    Loosely,
    Yes,
}

/// How strictly a run is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eye {
    /// As the scenario says. Numbers in texts may differ by [`NUMBERS`].
    Strict,
    /// Only what does not depend on what the device measures or is told.
    Calm,
}

impl Proof {
    pub fn new(d: &Design, sc: &Scenario, feeds: &[Feed]) -> Proof {
        let moves = moved(d, sc, feeds).into_iter().filter(|f| f.goes.contains(&sc.name)).map(|f| f.part).collect::<Vec<_>>();
        let feeds_it = |s: &Step| supply_step(s, feeds).is_some_and(|f| !(moves.contains(&f.part) && matters(d, s, f)));
        let trimmed = sc.steps.iter().any(|s| feeds_it(s) && supply_step(s, feeds).is_some_and(|f| matters(d, s, f) || is_other(s, f)));
        let mut scenario = sc.clone();
        scenario.steps.retain(|s| !feeds_it(s));
        let cut_short = scenario.steps.len() < sc.steps.len();
        let (mut rest, mut before) = (Vec::new(), Vec::new());
        for s in &scenario.steps {
            if let Action::Set { part, stimulus, .. } = &s.action {
                rest.push((*part, stimulus.clone(), at_start(d, sc, *part, stimulus)));
                // Every scenario knows how these have to be.
                if !moves.contains(part) {
                    before.push((*part, stimulus.clone(), untouched(d, *part, stimulus)));
                }
            }
        }
        // Set by hand so that attacks with heat reach the device, not the sensor.
        for (part, _) in d.parts.iter().enumerate() {
            if d.def(part).stimuli.iter().any(|s| s.name == FOLLOWS_AMBIENT) {
                let given = scenario.steps.iter().filter(|s| s.at == 0.0).find_map(|s| match &s.action {
                    Action::Set { part: p, stimulus, value, .. } if *p == part && stimulus == FOLLOWS_AMBIENT => Some(*value),
                    _ => None,
                });
                rest.retain(|(p, name, _)| (*p, name.as_str()) != (part, FOLLOWS_AMBIENT));
                rest.push((part, FOLLOWS_AMBIENT.into(), given.unwrap_or(scenario.ambient_c)));
            }
        }
        // Another scenario may have left it in another state.
        for f in feeds.iter().filter(|f| !f.goes.is_empty()) {
            let plugged = |sc: &Scenario| at_start(d, sc, f.part, CONNECTED);
            if d.def(f.part).stimuli.iter().any(|s| s.name == CONNECTED) {
                rest.push((f.part, CONNECTED.into(), if moves.contains(&f.part) { plugged(sc) } else { untouched(d, f.part, CONNECTED) }));
            }
            // As one that tries a wrong charger has. What this one says itself counts: a supply may give nothing until somebody turns it up.
            if let Some(knob) = &f.knob {
                rest.push((f.part, knob.clone(), at_start(d, sc, f.part, knob)));
            }
        }
        for list in [&mut rest, &mut before] {
            list.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
            list.dedup();
        }
        Proof {
            scenario,
            cut_short,
            trimmed,
            moves,
            stay: that_stay(d, feeds),
            rest,
            before,
            first: Vec::new(),
            again: Vec::new(),
            usual: Vec::new(),
            says: Said::default(),
            rails: Vec::new(),
            broken: Vec::new(),
        }
    }

    /// Whether the scenario turns this knob.
    pub fn turns(&self, part: PartId) -> bool {
        self.scenario.steps.iter().any(|s| matches!(&s.action, Action::Set { part: p, .. } | Action::Pulse { part: p, .. } if *p == part))
    }

    /// The world as the scenario needs to find it.
    pub fn rest(&self, run: &mut Run, attack: &[(f64, Move)]) -> Result<(), Diag> {
        put(run, &self.rest, attack)
    }

    /// The same without what the scenario does to this part, if it does anything.
    pub fn without(&self, part: PartId) -> Option<Proof> {
        let mut out = self.clone();
        out.scenario.steps.retain(|s| !matches!(&s.action, Action::Set { part: p, .. } | Action::Pulse { part: p, .. } if *p == part));
        (out.scenario.steps.len() < self.scenario.steps.len()).then_some(out)
    }

    /// Whether everything happens that the scenario says.
    pub fn is_complete(&self) -> bool {
        !self.trimmed
    }

    /// Whether the scenario itself does this.
    pub fn does(&self, d: &Design, what: &What) -> bool {
        acts_of(d, &self.scenario).iter().any(|a| a.what == *what)
    }

    /// How well each promise can still be asked for when this feed has another voltage, from
    /// runs with the usual one, the highest and the lowest.
    pub fn left_with(&self, d: &Design, feeds: &[Feed], f: &Feed, [usual, high, low]: [&SimReport; 3]) -> Vec<Held> {
        let range = f.range();
        // Behind a regulator nothing rises with the supply. What falls with it alone has lost
        // its regulator, and that is for the device to answer for, as is every other supply.
        let follows = |net: NetId, node: usize| {
            if d.nets[net].kind == NetKind::Power {
                return false;
            }
            let volts = |r: &SimReport| r.nodes[node].nets[net].max_volts;
            volts(high) / volts(usual) - 1.0 > FOLLOWS * (range.max / f.volts - 1.0)
        };
        let one = |(i, e): (usize, &Expectation)| {
            let checks = [high, low].map(|r| (&r.checks[i], &r.nodes[r.checks[i].node]));
            match e {
                Expectation::Volts { net, .. } if *net == f.net || follows(*net, checks[0].0.node) => Held::No,
                Expectation::Received { text, .. } => {
                    let moved =
                        |(c, n): &(&CheckResult, &NodeReport)| !c.passed && !says_so(d, e, c, n, 0.0) && says_so(d, e, c, n, f64::INFINITY);
                    if checks.iter().any(moved) && !self.tells_a_stimulus(d, feeds, text) { Held::Loosely } else { Held::Yes }
                }
                _ => Held::Yes,
            }
        };
        self.promises().enumerate().map(one).collect()
    }

    /// Whether a number in a text is what the scenario sets around the device, a temperature
    /// for example. That is no less true with another supply.
    fn tells_a_stimulus(&self, d: &Design, feeds: &[Feed], text: &str) -> bool {
        let numbers: Vec<f64> = pieces(text).iter().filter_map(|p| if let Piece::Number(v, _) = p { Some(*v) } else { None }).collect();
        let outside =
            |part: &PartId| matches!(d.def(*part).class, PartClass::Sensor | PartClass::Harness) && feeds.iter().all(|f| f.part != *part);
        let shown = |part: PartId, name: &str, value: f64| {
            let unit = d.def(part).stimuli.iter().find(|s| s.name == name).map(|s| s.default.unit);
            match unit {
                Some(Unit::Percent) => Some(100.0 * value),
                Some(Unit::One) | None => None,
                Some(_) => Some(value),
            }
        };
        let set = self.scenario.steps.iter().filter_map(|s| match &s.action {
            Action::Set { part, stimulus, value, .. } | Action::Pulse { part, stimulus, value, .. } => {
                Some((*part, stimulus.as_str(), *value))
            }
            _ => None,
        });
        let found = self.rest.iter().map(|(part, name, value)| (*part, name.as_str(), *value));
        let untold = d.parts.iter().enumerate().flat_map(|(part, _)| {
            let def = d.def(part);
            def.stimuli.iter().filter(|s| s.name != FOLLOWS_AMBIENT).map(move |s| (part, s.name.as_str(), s.default.value))
        });
        let values = set.chain(found).chain(untold).filter(|(part, ..)| outside(part)).filter_map(|(part, name, v)| shown(part, name, v));
        values.into_iter().any(|v| v != 0.0 && numbers.iter().any(|n| (n - v).abs() <= NUMBERS * v.abs()))
    }

    /// How the feeds are that it moves when it begins.
    pub fn supplies(&self) -> impl Iterator<Item = Move> {
        let of_feeds = self.rest.iter().filter(|(part, ..)| self.moves.contains(part));
        of_feeds.map(|(part, stimulus, value)| Move::Set { part: *part, stimulus: stimulus.clone(), value: *value, over: 0.0 })
    }

    pub fn seconds(&self) -> f64 {
        self.scenario.duration
    }

    /// The same surroundings, and nothing happens.
    pub fn quiet(&self, seconds: f64) -> Scenario {
        Scenario { duration: seconds, steps: Vec::new(), expects: Vec::new(), ..self.scenario.clone() }
    }

    /// Begins the scenario now, in other air than it says if `celsius` is given. What an
    /// attack that goes on has set stays so.
    pub fn begin(&self, d: &Design, run: &mut Run, celsius: Option<f64>, attack: &[(f64, Move)]) -> Result<(), Diag> {
        put(run, &self.rest, attack)?;
        match celsius {
            Some(ambient_c) => run.begin(d, &Scenario { ambient_c, ..self.scenario.clone() }, &RunOptions::default()),
            None => run.begin(d, &self.scenario, &RunOptions::default()),
        }
    }

    /// Whether it promises for a part of its time that a word does not come.
    pub fn times_a_silence(&self) -> bool {
        self.timed_silences().any(|t| t.is_some())
    }

    /// For each promise the part and the word of such a one.
    fn timed_silences(&self) -> impl Iterator<Item = Option<(PartId, &str)>> {
        self.promises().map(|e| match e {
            Expectation::NotReceived { part, text, from, to } if *from > 0.0 || *to < self.seconds() => Some((*part, text.as_str())),
            _ => None,
        })
    }

    /// Which promises an undisturbed device at work keeps wherever the scenario begins, by what it said while nothing happened to it: a
    /// word that comes by itself now and then stays away for a while by chance only.
    pub fn never_by_chance(&self, d: &Design, run: &mut Run) -> Result<Vec<bool>, Diag> {
        let seconds = self.seconds().clamp(LISTENS[0], LISTENS[1]);
        put(run, &self.rest, &[])?;
        run.begin(d, &self.quiet(seconds), &RunOptions::default())?;
        run.wait(seconds)?;
        let r = run.s.finish()?;
        let said =
            |(part, text): (PartId, &str)| r.nodes.iter().any(|n| n.consoles.get(&d.parts[part].path).is_some_and(|c| c.contains(text)));
        Ok(self.timed_silences().map(|t| !t.is_some_and(said)).collect())
    }

    /// The whole scenario, with nothing but what an attack that goes on has set.
    pub fn run(&self, d: &Design, run: &mut Run, attack: &[(f64, Move)]) -> Result<SimReport, Diag> {
        self.begin(d, run, None, attack)?;
        run.wait(self.seconds())?;
        run.s.finish()
    }

    /// Puts back what the scenario has changed: the next one may not even know of it.
    pub fn leave(&self, run: &mut Run, attack: &[(f64, Move)]) -> Result<(), Diag> {
        put(run, &self.before, attack)
    }

    /// The promises in the order of a report, one for each device that has to keep it.
    fn promises(&self) -> impl Iterator<Item = &Expectation> {
        let nodes = self.scenario.nodes;
        self.scenario.expects.iter().flat_map(move |e| std::iter::repeat_n(&e.check, if e.node.is_some() { 1 } else { nodes }))
    }

    /// Whether anything it promises would be missed on a device that is dead.
    pub fn tells(&self, held: &[Held]) -> bool {
        self.promises().zip(held).any(|(e, h)| *h != Held::No && !e.suits_the_dead())
    }

    /// The promises that hold from power-up on and not whenever the scenario begins, in its words.
    pub fn after_power_up(&self) -> Vec<String> {
        let words =
            self.scenario.expects.iter().flat_map(|e| std::iter::repeat_n(&e.text, if e.node.is_some() { 1 } else { self.scenario.nodes }));
        let mut out: Vec<String> = Vec::new();
        for (text, (first, again)) in words.zip(self.first.iter().zip(&self.again)) {
            if *first != Held::No && *again == Held::No && !out.contains(text) {
                out.push(text.clone());
            }
        }
        out
    }

    /// Which of the promises a device owes whatever it measures.
    pub fn never_excused(&self) -> impl Iterator<Item = bool> {
        self.promises().map(|e| matches!(e, Expectation::Volts { net, .. } if self.stay.contains(net)))
    }

    /// How well the promises were kept in a run.
    pub fn kept(&self, d: &Design, r: &SimReport) -> Vec<Held> {
        let one = |(e, c): (&Expectation, &CheckResult)| match e {
            _ if c.passed => Held::Yes,
            _ if says_so(d, e, c, &r.nodes[c.node], f64::INFINITY) => Held::Loosely,
            _ => Held::No,
        };
        self.promises().zip(&r.checks).map(one).collect()
    }

    /// The promises that were not kept although a healthy device keeps them.
    pub fn missed<'r>(&self, d: &Design, r: &'r SimReport, held: &[Held], eye: Eye) -> Vec<&'r CheckResult> {
        let kept = |e: &Expectation, c: &CheckResult, h: Held| {
            let n = &r.nodes[c.node];
            let share = if h == Held::Loosely || eye == Eye::Calm { f64::INFINITY } else { NUMBERS };
            h == Held::No || c.passed || says_so(d, e, c, n, share) || (eye == Eye::Calm && excused(d, &self.stay, e, c, n))
        };
        self.promises().zip(&r.checks).zip(held).filter(|((e, c), h)| !kept(e, c, **h)).map(|((_, c), _)| c).collect()
    }

    /// The same if the device works and only some numbers it promises lie a little outside: what
    /// was expected, what is seen now, and what was usual before. None if anything else is missed.
    pub fn beside(&self, d: &Design, r: &SimReport) -> Option<Vec<(String, String, String)>> {
        let missed = self.missed(d, r, &self.again, Eye::Strict);
        let one = |(i, (e, c)): (usize, (&Expectation, &CheckResult))| {
            if !missed.iter().any(|m| std::ptr::eq(*m, c)) {
                return None;
            }
            let numbers = matches!(e, Expectation::Volts { .. } | Expectation::Amps { .. } | Expectation::Frequency { .. });
            let before = self.usual.get(i).filter(|_| numbers).and_then(|all| widest(all));
            let (Some(before), Some(now)) = (before, ends(&c.measured)) else { return Some(None) };
            let close = |now: f64, before: f64| (now - before).abs() <= NUMBERS * before.abs();
            let little = close(now.0.min(before.0), before.0) && close(now.1.max(before.1), before.1);
            let (low, high) = (format_si(before.0, before.2), format_si(before.1, before.2));
            let usual = if low == high { low } else { format!("{low}..{high}") };
            Some(little.then(|| (c.text.clone(), c.measured.clone(), usual)))
        };
        self.promises().zip(&r.checks).enumerate().filter_map(one).collect()
    }

    /// Whether two runs say the same as far as the scenario asks: each promise finds what it found, and the terminals
    /// that it listens to hear the same.
    pub fn shows_no_difference(&self, d: &Design, a: &SimReport, b: &SimReport) -> bool {
        let same = |((e, x), y): ((&Expectation, &CheckResult), &CheckResult)| {
            let measured = x.measured == y.measured
                || matches!((ends(&x.measured), ends(&y.measured)), (Some(x), Some(y)) if near(x.0, y.0) && near(x.1, y.1));
            x.passed == y.passed && measured && heard(d, e, &a.nodes[x.node]) == heard(d, e, &b.nodes[y.node])
        };
        self.promises().zip(&a.checks).zip(&b.checks).all(same)
    }

    /// Texts that came with other numbers where that is allowed, though it is not `usually`, and
    /// the line with those numbers.
    pub fn other_numbers(&self, d: &Design, r: &SimReport, held: &[Held], usually: &[Held]) -> Vec<(String, String)> {
        let promises = self.promises().zip(&r.checks).zip(held.iter().zip(usually));
        let other = |((e, c), (h, u)): ((&Expectation, &CheckResult), (&Held, &Held))| {
            let Expectation::Received { text, .. } = e else { return None };
            let n = &r.nodes[c.node];
            let differs = (*h, *u) == (Held::Loosely, Held::Yes) && !c.passed && !says_so(d, e, c, n, NUMBERS);
            let line = heard(d, e, n)?.lines().rfind(|l| says(l, text, f64::INFINITY))?;
            differs.then(|| (c.text.clone(), line.trim().to_string()))
        };
        promises.filter_map(other).collect()
    }

    /// Other promises that a healthy device keeps and that were broken here in a way that is excused while a sensor is moved, and
    /// what was seen.
    pub fn otherwise_seen(&self, d: &Design, r: &SimReport, held: &[Held]) -> Vec<(String, String)> {
        let one = |((e, c), h): ((&Expectation, &CheckResult), &Held)| {
            let text = matches!(e, Expectation::Received { .. } | Expectation::NotReceived { .. });
            let broken = !text && *h != Held::No && !c.passed && excused(d, &self.stay, e, c, &r.nodes[c.node]);
            broken.then(|| (c.text.clone(), c.measured.clone()))
        };
        self.promises().zip(&r.checks).zip(held).filter_map(one).collect()
    }

    /// Texts that a healthy device says and that did not come in this run, not even with
    /// other numbers, and the last thing that it said instead.
    pub fn otherwise(&self, d: &Design, r: &SimReport, held: &[Held]) -> Vec<(String, String)> {
        let instead = |((e, c), h): ((&Expectation, &CheckResult), &Held)| {
            let Expectation::Received { text, .. } = e else { return None };
            let said = heard(d, e, &r.nodes[c.node])?;
            let last = said.lines().rfind(|l| !l.trim().is_empty())?;
            let missing = *h != Held::No && !c.passed && !says(said, text, f64::INFINITY);
            missing.then(|| (c.text.clone(), last.trim().to_string()))
        };
        self.promises().zip(&r.checks).zip(held).filter_map(instead).collect()
    }
}

/// The feed that a step does something to.
fn supply_step<'f>(s: &Step, feeds: &'f [Feed]) -> Option<&'f Feed> {
    let (Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. }) = &s.action else { return None };
    feeds.iter().find(|f| f.part == *part && (f.knob.as_ref() == Some(stimulus) || stimulus == CONNECTED))
}

/// Whether a step is more than the voltage with which the device is fed anyway, or a plug that is in already.
fn matters(d: &Design, s: &Step, f: &Feed) -> bool {
    match &s.action {
        Action::Set { stimulus, value, .. } if s.at == 0.0 => stimulus == CONNECTED && *value != untouched(d, f.part, stimulus),
        _ => true,
    }
}

/// Whether a step gives the device another voltage than it has anyway.
fn is_other(s: &Step, f: &Feed) -> bool {
    matches!(&s.action, Action::Set { stimulus, value, .. } if stimulus != CONNECTED && *value != f.volts)
}

/// Feeds that a scenario plugs in, takes away or changes while it runs, or that are away in it.
pub fn moved<'f>(d: &Design, sc: &Scenario, feeds: &'f [Feed]) -> Vec<&'f Feed> {
    let does = |f: &&Feed| sc.steps.iter().any(|s| supply_step(s, feeds).is_some_and(|x| std::ptr::eq(x, *f) && matters(d, s, f)));
    feeds.iter().filter(does).collect()
}

/// What differs by less is no answer of the device.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.01 * a.abs().max(b.abs())
}

/// `3.29V..3.31V`, or one value.
fn ends(measured: &str) -> Option<(f64, f64, Unit)> {
    let (low, high) = measured.split_once("..").unwrap_or((measured, measured));
    let (low, high) = (Quantity::parse(low).ok()?, Quantity::parse(high).ok()?);
    Some((low.value, high.value, high.unit))
}

fn widest(all: &[String]) -> Option<(f64, f64, Unit)> {
    let all: Vec<_> = all.iter().map(|m| ends(m)).collect::<Option<_>>()?;
    all.into_iter().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2))
}

/// Sets stimuli to these values, but for those that an attack has set.
fn put(run: &mut Run, values: &[(PartId, String, f64)], attack: &[(f64, Move)]) -> Result<(), Diag> {
    let taken = |part: PartId, name: &str| {
        attack.iter().any(|(_, m)| matches!(m, Move::Set { part: p, stimulus, .. } if *p == part && stimulus == name))
    };
    let free = values.iter().filter(|(part, name, _)| !taken(*part, name));
    free.into_iter().try_for_each(|(part, name, value)| run.set(*part, name, *value, 0.0))
}

/// The one stimulus that the runtime ties to the air until somebody sets it.
pub const FOLLOWS_AMBIENT: &str = "temperature";

/// What a promise is about; the more different ones, the more a scenario says.
pub fn subject(e: &Expectation) -> Option<String> {
    about(e).filter(|_| !e.suits_the_dead())
}

/// The same, even if a dead device would do.
pub fn about(e: &Expectation) -> Option<String> {
    Some(match e {
        Expectation::Received { part, .. } | Expectation::Stays { part, .. } => format!("text {part}"),
        Expectation::NotReceived { .. } => return None,
        Expectation::Fault { part, .. } => format!("fault {part}"),
        Expectation::Volts { net, .. } => format!("volts {net}"),
        Expectation::Amps { part, .. } => format!("amps {part}"),
        Expectation::Busy { part, .. } => format!("busy {part}"),
        Expectation::Temperature { part, .. } => format!("temperature {part}"),
        Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => format!("edges {net}"),
        Expectation::Shows { part, .. } | Expectation::ShowsThroughout { part, .. } => format!("light {part}"),
        Expectation::Blinks { part, .. }
        | Expectation::Lit { part, .. }
        | Expectation::LitThroughout { part, .. }
        | Expectation::Color { part, .. }
        | Expectation::ColorThroughout { part, .. } => format!("light {part}"),
    })
}

/// The net whose edges a promise counts.
pub fn edges(e: &Expectation) -> Option<NetId> {
    match e {
        Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => Some(*net),
        _ => None,
    }
}

/// What a terminal received that is promised a text.
fn heard<'r>(d: &Design, e: &Expectation, n: &'r NodeReport) -> Option<&'r str> {
    let (Expectation::Received { part, .. } | Expectation::Stays { part, .. }) = e else { return None };
    n.consoles.get(&d.parts[*part].path).map(String::as_str)
}

/// Whether a text that did not come came with other numbers, which may differ by this
/// share. By the end of the scenario will do.
fn says_so(d: &Design, e: &Expectation, c: &CheckResult, n: &NodeReport, share: f64) -> bool {
    let Expectation::Received { text, .. } = e else { return false };
    c.measured == "not received" && heard(d, e, n).is_some_and(|h| says(h, text, share))
}

/// A promise that was broken in a way that does not matter while a sensor is moved.
fn excused(d: &Design, stay: &[NetId], e: &Expectation, c: &CheckResult, n: &NodeReport) -> bool {
    match e {
        // It says something else, and only its scenarios could tell whether that is right.
        Expectation::Received { .. } | Expectation::Stays { .. } => heard(d, e, n).is_some_and(|h| !h.trim().is_empty()),
        // Something that the device says when it has reason to.
        Expectation::NotReceived { text, .. } => wanted_somewhere(d, text),
        Expectation::Volts { net, .. } => !stay.contains(net),
        Expectation::Lit { .. } => !e.suits_the_dead() && c.measured != "0 pixels",
        // As many points differ as the picture lights: nothing is shown.
        Expectation::Shows { picture, .. } => {
            let lit = picture.lit();
            !e.suits_the_dead() && !c.measured.starts_with(&format!("{lit} point"))
        }
        Expectation::ShowsThroughout { .. } => true,
        Expectation::Color { .. } => !e.suits_the_dead() && c.measured != Rgb::BLACK.to_string(),
        Expectation::Amps { .. }
        | Expectation::Fault { .. }
        | Expectation::Temperature { .. }
        | Expectation::Busy { .. }
        | Expectation::Frequency { .. }
        | Expectation::Pulses { .. }
        | Expectation::Blinks { .. }
        | Expectation::LitThroughout { .. }
        | Expectation::ColorThroughout { .. } => true,
    }
}

/// Supplies that have to be there whatever the device measures: all but those that some scenario wants to be gone after it
/// did something that is not done to the feeds, as an emergency stop takes away what a motor lives on.
fn that_stay(d: &Design, feeds: &[Feed]) -> Vec<NetId> {
    /// Below this share of its voltage it is off.
    const OFF: f64 = 0.5;
    let goes = |net: NetId, volts: f64, sc: &Scenario| {
        let gone_from = sc.expects.iter().filter_map(|e| match &e.check {
            Expectation::Volts { net: n, range, from, .. } if *n == net && range.max < OFF * volts => Some(*from),
            _ => None,
        });
        let done = |from: f64| sc.steps.iter().any(|s| s.at < from && !matches!(s.action, Action::Ambient { .. }));
        gone_from.into_iter().any(done) && moved(d, sc, feeds).is_empty()
    };
    let supplies = d.nets.iter().enumerate().filter(|(_, n)| n.kind == NetKind::Power);
    supplies.filter(|(net, n)| n.volts.is_none_or(|v| !d.scenarios.iter().any(|sc| goes(*net, v, sc)))).map(|(net, _)| net).collect()
}

fn wanted_somewhere(d: &Design, text: &str) -> bool {
    d.scenarios
        .iter()
        .flat_map(|s| &s.expects)
        .any(|e| matches!(&e.check, Expectation::Received { text: t, .. } if t.contains(text) || text.contains(t.as_str())))
}

enum Piece<'a> {
    Words(&'a str),
    /// Value, and one in its last digit.
    Number(f64, f64),
}

/// Whether `heard` contains `wanted` when numbers may differ by a share of their
/// value, and by one in the last digit in any case.
pub fn says(heard: &str, wanted: &str, share: f64) -> bool {
    let wanted = pieces(wanted);
    heard.char_indices().any(|(i, _)| fits(&heard[i..], &wanted, share))
}

fn pieces(mut text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    while !text.is_empty() {
        let digit = text.find(|c: char| c.is_ascii_digit()).unwrap_or(text.len());
        let words = text[..digit].strip_suffix('-').filter(|_| digit < text.len()).map_or(digit, str::len);
        if words > 0 {
            out.push(Piece::Words(&text[..words]));
        }
        text = &text[words..];
        if let Some((value, step, length)) = number(text) {
            out.push(Piece::Number(value, step));
            text = &text[length..];
        }
    }
    out
}

/// A number at the beginning of a text: value, one in the last digit, length.
fn number(text: &str) -> Option<(f64, f64, usize)> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(text.starts_with('-'));
    let whole = digits(&text[sign..]);
    if whole == 0 {
        return None;
    }
    let mut end = sign + whole;
    let fraction = text[end..].strip_prefix('.').map_or(0, digits);
    if fraction > 0 {
        end += 1 + fraction;
    }
    Some((text[..end].parse().ok()?, 0.1f64.powi_(fraction as i32), end))
}

/// A bare 0 or 1.
fn is_flag(value: f64, last_digit: f64) -> bool {
    last_digit == 1.0 && (value == 0.0 || value == 1.0)
}

fn fits(mut heard: &str, wanted: &[Piece], share: f64) -> bool {
    wanted.iter().all(|p| match p {
        Piece::Words(w) => heard.strip_prefix(w).map(|rest| heard = rest).is_some(),
        Piece::Number(value, step) => match number(heard) {
            // A yes is no measurement that came out one higher than a no.
            Some((seen, last, _)) if seen != *value && share.is_finite() && is_flag(seen, last) && is_flag(*value, *step) => false,
            Some((seen, _, length)) if (seen - value).abs() <= share * value.abs() + step * 1.001 => {
                heard = &heard[length..];
                true
            }
            _ => false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redteam::device::Surface;

    #[test]
    fn numbers_may_differ() {
        let heard = "2 T=22.9 RH=45\n";
        assert!(says(heard, "T=23.0", NUMBERS));
        assert!(says(heard, "RH=44", NUMBERS));
        assert!(!says(heard, "T=26.0", NUMBERS));
        assert!(says(heard, "T=26.0", f64::INFINITY));
        assert!(!says(heard, "T = 23.0", f64::INFINITY));
        assert!(!says("T=\n", "T=23.0", f64::INFINITY));
        assert!(says("T=-40.0", "T=23.0", f64::INFINITY));
        assert!(says("T=-9.8", "T=-10.0", NUMBERS));
        assert!(!says("T=9.8", "T=-10.0", NUMBERS));
        assert!(says("sentinel 0.1.0", "sentinel 0.1.0", NUMBERS));
        assert!(says("grüße 5", "e 5", 0.0));
        assert!(!says("", "x", 1.0));
    }

    /// Somebody has plugged in the charger of another device. The next scenario finds the usual one, and so does this one when it begins again.
    #[test]
    fn the_usual_charger_is_there_again() {
        let mut p = nihilo_lang::Project::detached();
        let device = "use passive\nuse world/adapter\nuse world/bench-supply\ndevice X {\n net V 5V\n net C 5V\n net GND ground\n \
             V -- r: Res(10k) -- GND\n C -- q: Res(10k) -- GND\n \
             harness { psu: BenchSupply; psu.P -- V; psu.N -- GND; charger: Adapter(5V); charger.P -- C; charger.N -- GND }\n}\n\
             scenario wrong for 1ms { at 0.5ms set charger.level 19V; expect volts V 4V..6V }\nscenario usual for 1ms { expect volts C 4V..6V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let mut feeds = Surface::of(&d).feeds;
        feeds.iter_mut().filter(|f| f.name == "charger").for_each(|f| f.goes.push("wrong".into()));
        for sc in &d.scenarios {
            let p = Proof::new(&d, sc, &feeds);
            let level: Vec<f64> = p.rest.iter().filter(|(_, name, _)| name == "level").map(|(.., v)| *v).collect();
            assert_eq!(level, [5.0], "{}", sc.name);
        }
    }

    /// A supply that gives nothing until a scenario turns it up, and one scenario that turns it further while the device works: the others
    /// find it as they say themselves.
    #[test]
    fn each_scenario_finds_the_supply_that_it_asks_for() {
        let mut p = nihilo_lang::Project::detached();
        let device = "use passive\nuse world/bench-supply\ndevice X {\n net V 12V\n net GND ground\n V -- r: Res(10k) -- GND\n \
             harness { psu: BenchSupply; psu.P -- V; psu.N -- GND }\n}\n\
             scenario usual for 1ms { set psu.volts 12V; expect volts V 11V..13V }\n\
             scenario lifted for 1ms { set psu.volts 12V; at 0.5ms set psu.volts 14V; expect volts V 11V..15V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let mut feeds = Surface::of(&d).feeds;
        feeds.iter_mut().for_each(|f| f.goes.push("lifted".into()));
        for sc in &d.scenarios {
            let p = Proof::new(&d, sc, &feeds);
            let volts: Vec<f64> = p.rest.iter().filter(|(_, name, _)| name == "volts").map(|(.., v)| *v).collect();
            assert_eq!(volts, [12.0], "{}", sc.name);
        }
    }

    #[test]
    fn a_yes_is_not_a_no() {
        assert!(!says("door=0 T=5", "door=1", NUMBERS) && !says("ok 1", "ok 0", NUMBERS));
        assert!(says("door=1", "door=1", NUMBERS) && says("door=0", "door=1", f64::INFINITY));
        assert!(says("I=0.0", "I=0.1", NUMBERS) && says("n=2", "n=1", NUMBERS) && says("n=10", "n=11", NUMBERS));
    }

    #[test]
    fn a_minus_belongs_to_the_number() {
        assert!(says("node-7 ready", "node-7", 0.0));
        assert!(says("x -7", "x -8", 0.5));
        assert!(says("a--", "a--", 0.0));
        assert!(!says("x 7", "x -7", 0.5));
    }
}
