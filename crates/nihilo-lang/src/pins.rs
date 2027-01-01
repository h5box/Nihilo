//! Pin assignment: gives every `mcu.pwm(buzz)` in the source real pins, so that
//! no two functions fight over a pin, a peripheral channel or a remap field.
//!
//! Which map serves a function is searched depth first. Within a map each role has
//! its own list of pins, so whether all roles of all functions get one is a matching,
//! which grows with the search; a branch ends as soon as somebody is left without. Of
//! several equal requests only one order is tried.

use nihilo_ir::{FunctionDef, FunctionMap, Interface, PartDef};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Request {
    pub interface: Interface,
    pub label: String,
    /// Pins the source insists on: role -> pin index.
    pub fixed: BTreeMap<String, usize>,
    /// Pins recorded in the lock file, `None` for a role that had none.
    pub locked: Option<Vec<Option<usize>>>,
    /// Roles that lead nowhere and get no pin.
    pub open: Vec<usize>,
    /// Pins that would not survive what other parts put on the wire.
    pub unfit: Vec<usize>,
}

/// Index into the `maps` of the request's function definition.
pub type Choice = usize;

#[derive(Debug, Default, PartialEq)]
pub struct Assignment {
    pub choices: Vec<Choice>,
    /// The pin of every role, per request; `None` for an open one.
    pub pins: Vec<Vec<Option<usize>>>,
    /// Requests that could not keep the pins of the lock file.
    pub moved: Vec<usize>,
    /// PWM outputs on one timer: they have the same frequency.
    pub shared: Vec<(usize, usize)>,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The chip has no such function at all.
    NoFunction { request: usize },
    /// Every way to route it needs a pin that is wired elsewhere or is not the
    /// one the source insists on.
    BadPins { request: usize },
    /// There are simply not enough pins.
    TooMany { needed: usize, free: usize },
    /// Each function fits alone, together they do not; without any one of these
    /// they would.
    Conflict { requests: Vec<usize> },
}

pub fn function(def: &PartDef, interface: Interface) -> Option<&FunctionDef> {
    def.functions.iter().find(|f| f.interface == interface)
}

/// Whether a map of `f` can have the pins the source insists on.
pub fn obeys(f: &FunctionDef, m: &FunctionMap, fixed: &BTreeMap<String, usize>) -> bool {
    fixed.iter().all(|(role, pin)| f.roles.iter().position(|x| x == role).is_some_and(|k| m.pins[k].contains(pin)))
}

/// Two functions may coexist, as long as there are pins for both, when they do not
/// need the same peripheral channel and agree on every remap field both depend on.
pub fn compatible(a: &FunctionMap, b: &FunctionMap) -> bool {
    let same = !a.peripheral.is_empty() && a.peripheral == b.peripheral;
    if same && (a.channel.is_none() || b.channel.is_none() || a.channel == b.channel) {
        return false;
    }
    a.remap.iter().all(|(k, v)| b.remap.get(k).is_none_or(|w| w == v))
}

/// A map of a request with the pins that are left for each role, best first.
#[derive(Clone, Debug, PartialEq)]
struct Way {
    choice: Choice,
    pins: Vec<Vec<usize>>,
}

impl Way {
    /// `None` if a role has no pin left.
    fn with(&self, allowed: impl Fn(usize, usize) -> bool) -> Option<Way> {
        let left = |(role, pins): (usize, &Vec<usize>)| pins.iter().copied().filter(|&p| allowed(role, p)).collect::<Vec<_>>();
        let pins: Vec<Vec<usize>> = self.pins.iter().enumerate().map(left).collect();
        pins.iter().all(|p| !p.is_empty()).then_some(Way { choice: self.choice, pins })
    }
}

/// Picks a map and pins per request. `taken` are pins wired up directly in source.
pub fn assign(def: &PartDef, requests: &[Request], taken: &[usize]) -> Result<Assignment, Failure> {
    let mut options: Vec<Vec<Way>> = Vec::new();
    for (i, r) in requests.iter().enumerate() {
        let f = function(def, r.interface).ok_or(Failure::NoFunction { request: i })?;
        let ok = |role: usize, pin: usize| !taken.contains(&pin) && r.fixed.get(&f.roles[role]).is_none_or(|p| *p == pin);
        // An open role holds a pin that no chip has and nobody else wants, so that the search needs to know nothing of it.
        let nowhere = |role: usize| def.pins.len() + requests[..i].iter().map(|r| r.open.len()).sum::<usize>() + role;
        let pins = |m: &FunctionMap| {
            let of = |(role, pins): (usize, &Vec<usize>)| match r.open.iter().position(|o| *o == role) {
                Some(k) => vec![nowhere(k)],
                None => pins.clone(),
            };
            m.pins.iter().enumerate().map(of).collect()
        };
        let all = f.maps.iter().enumerate().map(|(choice, m)| Way { choice, pins: pins(m) });
        let all: Vec<Way> = all.filter_map(|w| w.with(ok)).collect();
        if all.is_empty() {
            return Err(Failure::BadPins { request: i });
        }
        // A pin that needs a level shifter is better than none.
        let fit: Vec<Way> = all.iter().filter_map(|w| w.with(|_, p| !r.unfit.contains(&p))).collect();
        options.push(if fit.is_empty() { all } else { fit });
    }
    let search = Search { def, requests };

    // Outputs of one timer have one frequency, so as few as possible share one. To prove that
    // it cannot be fewer may take longer than anybody waits: after STEPS one more is allowed.
    let pwm: Vec<usize> = (0..requests.len()).filter(|&i| requests[i].interface == Interface::Pwm).collect();
    let mut timers: BTreeSet<&str> = BTreeSet::new();
    for &i in &pwm {
        timers.extend(options[i].iter().map(|w| search.map(i, w.choice).peripheral.as_str()));
    }
    let pairs = |n: usize| n * n.saturating_sub(1) / 2;
    let least_shared = timers.len().checked_sub(1).map_or(0, |last| {
        let (each, more) = (pwm.len() / (last + 1), pwm.len() % (last + 1));
        more * pairs(each + 1) + (last + 1 - more) * pairs(each)
    });

    // The board that exists counts more than any wish.
    let locked: Vec<usize> = (0..requests.len()).filter(|&i| !search.keep(i, &options[i]).is_empty()).collect();
    let attempt = |released: &[usize]| {
        let kept: Vec<Vec<Way>> = (0..requests.len())
            .map(|i| if locked.contains(&i) && !released.contains(&i) { search.keep(i, &options[i]) } else { options[i].clone() })
            .collect();
        let any = search.run(&kept, usize::MAX, usize::MAX)?;
        let most = search.sharing(&any);
        let mut best = (least_shared..most).find_map(|n| search.run(&kept, n, STEPS)).unwrap_or(any);
        search.spread(&mut best, &kept, taken);
        Some(best)
    };
    let mut released: Vec<usize> = Vec::new();
    let mut found = attempt(&released);
    if found.is_none() && !locked.is_empty() {
        let singles = locked.iter().map(|&a| vec![a]);
        let pairs = locked.iter().enumerate().flat_map(|(i, &a)| locked[i + 1..].iter().map(move |&b| vec![a, b]));
        for set in singles.chain(pairs).chain([locked.clone()]) {
            found = attempt(&set);
            if found.is_some() {
                released = set;
                break;
            }
        }
        // Take back whatever need not move after all.
        for i in released.clone() {
            let fewer: Vec<usize> = released.iter().copied().filter(|&x| x != i).collect();
            if let Some(better) = attempt(&fewer) {
                (found, released) = (Some(better), fewer);
            }
        }
    }
    let Some(found) = found else { return Err(search.reason(&options, taken)) };
    let (choices, pins): (Vec<Choice>, Vec<Vec<usize>>) = found.into_iter().unzip();

    let map = |i: usize| search.map(i, choices[i]);
    let mut shared = Vec::new();
    for (k, &a) in pwm.iter().enumerate() {
        shared.extend(pwm[k + 1..].iter().filter(|&&b| map(a).peripheral == map(b).peripheral).map(|&b| (a, b)));
    }
    let there = |p: usize| Some(p).filter(|p| *p < def.pins.len());
    let pins: Vec<Vec<Option<usize>>> = pins.into_iter().map(|all| all.into_iter().map(there).collect()).collect();
    // Also those whose old pins the source has given away. A role that is new or has gone moves nothing.
    let elsewhere = |(old, new): (&Option<usize>, &Option<usize>)| old.is_some() && new.is_some() && old != new;
    let has_moved = |old: &Vec<Option<usize>>, new: &[Option<usize>]| old.len() != new.len() || old.iter().zip(new).any(elsewhere);
    let moved = (0..requests.len()).filter(|&i| requests[i].locked.as_ref().is_some_and(|old| has_moved(old, &pins[i]))).collect();
    Ok(Assignment { moved, shared, choices, pins })
}

/// Of a map: pins whose names end in the same number have one line in common that tells the chip of a change.
const LINE_BY_NUMBER: &str = "line-by-number";

/// How many maps are tried before a search for fewer outputs on one timer is given up.
const STEPS: usize = 5000;

/// What a request gets: a map and a pin per role.
type Routed = (Choice, Vec<usize>);

struct Search<'a> {
    def: &'a PartDef,
    requests: &'a [Request],
}

impl<'a> Search<'a> {
    fn map(&self, request: usize, c: Choice) -> &'a FunctionMap {
        &function(self.def, self.requests[request].interface).unwrap().maps[c]
    }

    /// The options that leave the request where the lock file has it.
    fn keep(&self, i: usize, options: &[Way]) -> Vec<Way> {
        let Some(pins) = &self.requests[i].locked else { return Vec::new() };
        let stays = |role: usize, p: usize| p >= self.def.pins.len() || pins[role].is_none_or(|old| old == p);
        options.iter().filter(|w| w.pins.len() == pins.len()).filter_map(|w| w.with(stays)).collect()
    }

    /// Pairs of PWM outputs that share a timer.
    fn sharing(&self, all: &[Routed]) -> usize {
        let mut load: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, (choice, _)) in all.iter().enumerate().filter(|(i, _)| self.requests[*i].interface == Interface::Pwm) {
            *load.entry(&self.map(i, *choice).peripheral).or_default() += 1;
        }
        load.into_values().map(|n| n * (n - 1) / 2).sum()
    }

    /// Which line a pin has that wakes the chip, where inputs have to share them: `attr line-by-number`.
    fn line(&self, i: usize, choice: Choice, pin: usize) -> Option<&'a str> {
        let by_number = self.requests[i].interface == Interface::Input && self.map(i, choice).attrs.get(LINE_BY_NUMBER) == Some(&1);
        if !by_number {
            return None;
        }
        let name = &self.def.pins[pin].name;
        Some(&name[name.trim_end_matches(|c: char| c.is_ascii_digit()).len()..])
    }

    /// Two inputs on one line cannot both wake the chip. So each gets one of its own as long as there is a pin for
    /// that: a free one, or that of an output, which takes its place.
    fn spread(&self, all: &mut [Routed], options: &[Vec<Way>], taken: &[usize]) {
        let lines = |all: &[Routed], but: usize| -> Vec<&str> {
            let others = all.iter().enumerate().filter(|(j, r)| *j != but && !r.1.is_empty());
            others.filter_map(|(j, (choice, pins))| self.line(j, *choice, pins[0])).collect()
        };
        for i in 0..all.len() {
            let (choice, pins) = all[i].clone();
            let Some(line) = pins.first().and_then(|&p| self.line(i, choice, p)) else { continue };
            let others = lines(all, i);
            if !others.contains(&line) {
                continue;
            }
            let ways = || options[i].iter().flat_map(|w| w.pins[0].iter().map(|&p| (w.choice, p)));
            let own_line = |&(choice, pin): &(Choice, usize)| self.line(i, choice, pin).is_none_or(|l| !others.contains(&l));
            let owner = |pin: usize| all.iter().position(|r| r.1.contains(&pin));
            if let Some((choice, pin)) = ways().filter(own_line).find(|w| !taken.contains(&w.1) && owner(w.1).is_none()) {
                all[i] = (choice, vec![pin]);
                continue;
            }
            // The pin that i has now, for the output
            let gives = |k: usize| {
                let plain = self.requests[k].interface == Interface::Output && all[k].1.len() == 1;
                let way = options[k].iter().find(|w| w.pins[0].contains(&pins[0]));
                way.filter(|_| plain).map(|w| w.choice)
            };
            let swap = ways().filter(own_line).find_map(|(choice, pin)| owner(pin).and_then(|k| Some((choice, pin, k, gives(k)?))));
            if let Some((choice, pin, k, for_output)) = swap {
                all[i] = (choice, vec![pin]);
                all[k] = (for_output, pins);
            }
        }
    }

    /// At most `sharing` pairs of PWM outputs may use one timer. Requests with no
    /// options are left out. Tries `steps` maps at the most.
    fn run(&self, options: &[Vec<Way>], sharing: usize, mut steps: usize) -> Option<Vec<Routed>> {
        let there = (0..options.len()).filter(|&i| !options[i].is_empty());
        let plain = |i: usize, w: &Way| {
            let m = self.map(i, w.choice);
            m.peripheral.is_empty() && m.remap.is_empty() && m.pins.len() == 1
        };
        let (plain, mut hard): (Vec<usize>, Vec<usize>) = there.partition(|&i| options[i].iter().all(|w| plain(i, w)));
        // Most constrained first, equal ones side by side.
        hard.sort_by_key(|&i| (options[i].len(), self.requests[i].interface.name(), i));
        // From the start every role holds a pin that one of its maps offers, so that a chip with
        // too few is found out before anything is tried. Choosing a map then only takes pins away.
        // Of the PWM outputs there may be many: `room_for_pwm` looks after them.
        let mut wires = Wires::default();
        let is_pwm = |i: usize| self.requests[i].interface == Interface::Pwm;
        let all_fit = hard.iter().filter(|&&i| !is_pwm(i)).chain(&plain).all(|&i| {
            (0..options[i][0].pins.len()).all(|role| {
                let ways = options[i].iter().flat_map(|w| w.pins[role].iter().map(|&p| (w.choice, p))).collect();
                wires.add(i, role, ways)
            })
        });
        let mut chosen = Vec::new();
        if !all_fit || !self.go(&hard, options, sharing, &wires, &mut chosen, &mut steps) {
            return None;
        }
        // Once more from the start: who has the least choice comes first and gets what it
        // likes best, plain inputs and outputs take what is left.
        let mut wants: Vec<Want> = hard.iter().zip(&chosen).flat_map(|(&i, &k)| wants(i, &options[i][k])).collect();
        wants.sort_by_key(|w| w.ways.len());
        let mut order = Wires::default();
        for w in wants {
            let fits = order.add(w.request, w.role, w.ways);
            debug_assert!(fits, "the search has found pins for all");
        }
        let rest: Vec<Want> = wires.wants.into_iter().filter(|w| plain.contains(&w.request)).collect();
        // Chips with a line for every pin are older than the choice of pins within a line.
        let old = rest.iter().all(|w| options[w.request].iter().all(|way| self.map(w.request, way.choice).pins[0].len() == 1));
        let order = old.then(|| order.with_plain(&rest)).flatten().unwrap_or_else(|| {
            for w in rest {
                let fits = order.add(w.request, w.role, w.ways);
                debug_assert!(fits, "the search has found pins for all");
            }
            order
        });
        let mut out: Vec<Routed> = vec![(0, Vec::new()); options.len()];
        let mut got = order.wants;
        got.sort_by_key(|w| (w.request, w.role));
        for w in got {
            let (choice, pin) = w.ways[w.got];
            out[w.request].0 = choice;
            out[w.request].1.push(pin);
        }
        Some(out)
    }

    /// Gives `hard[chosen.len()]` and all behind it a map, as an index into its options.
    fn go(&self, hard: &[usize], options: &[Vec<Way>], sharing: usize, wires: &Wires, chosen: &mut Vec<usize>, steps: &mut usize) -> bool {
        let depth = chosen.len();
        let Some(&i) = hard.get(depth) else { return true };
        let twin = depth
            .checked_sub(1)
            .map(|k| hard[k])
            .filter(|&j| self.requests[j].interface == self.requests[i].interface && options[j] == options[i]);
        let more = self.least_more(hard, options, chosen);
        if more > sharing || more == usize::MAX {
            return false;
        }
        if !self.room_for_pwm(hard, options, wires, chosen) {
            return false;
        }
        let first = wires.wants.iter().position(|w| w.request == i);
        let pwm = self.requests[i].interface == Interface::Pwm;
        for (k, way) in options[i].iter().enumerate() {
            // Swapping two equal requests gives nothing new.
            if twin.is_some() && k < chosen[depth - 1] {
                continue;
            }
            let m = self.map(i, way.choice);
            let mut used = (0..depth).map(|d| (hard[d], self.map(hard[d], options[hard[d]][chosen[d]].choice)));
            if used.clone().any(|(_, u)| !compatible(m, u)) {
                continue;
            }
            let on_timer =
                |(j, u): &(usize, &FunctionMap)| pwm && self.requests[*j].interface == Interface::Pwm && u.peripheral == m.peripheral;
            let Some(sharing) = sharing.checked_sub(used.by_ref().filter(on_timer).count()) else { continue };
            let Some(left) = steps.checked_sub(1) else { return false };
            *steps = left;
            let mut wires = wires.clone();
            let fits = |w: Want| match first {
                Some(first) => wires.narrow(first + w.role, w.ways),
                None => wires.add(i, w.role, w.ways),
            };
            if !wants(i, way).all(fits) {
                continue;
            }
            chosen.push(k);
            if self.go(hard, options, sharing, &wires, chosen, steps) {
                return true;
            }
            chosen.pop();
        }
        false
    }

    /// Whether as many channels as there are PWM outputs still to come can have pins beside
    /// everybody else. Where all outputs are alike this is the whole truth.
    fn room_for_pwm(&self, hard: &[usize], options: &[Vec<Way>], wires: &Wires, chosen: &[usize]) -> bool {
        let to_come: Vec<usize> = hard[chosen.len()..].iter().copied().filter(|&i| self.requests[i].interface == Interface::Pwm).collect();
        let used: Vec<&FunctionMap> = hard.iter().zip(chosen).map(|(&i, &k)| self.map(i, options[i][k].choice)).collect();
        let mut channels: BTreeMap<(&str, Option<u32>), BTreeSet<usize>> = BTreeMap::new();
        for (n, &i) in to_come.iter().enumerate() {
            if n > 0 && options[to_come[n - 1]] == options[i] {
                continue;
            }
            for w in &options[i] {
                let m = self.map(i, w.choice);
                if used.iter().all(|u| compatible(m, u)) {
                    channels.entry((&m.peripheral, m.channel)).or_default().extend(&w.pins[0]);
                }
            }
        }
        let mut wires = wires.clone();
        let nobody = self.requests.len();
        let with_pin = channels.into_values().filter(|pins| wires.add(nobody, 0, pins.iter().map(|&p| (0, p)).collect()));
        with_pin.take(to_come.len()).count() == to_come.len()
    }

    /// Pairs of PWM outputs that must share a timer beside those that do so far, even if every
    /// output still to come could have any channel of any timer that is left.
    fn least_more(&self, hard: &[usize], options: &[Vec<Way>], chosen: &[usize]) -> usize {
        let is_pwm = |i: usize| self.requests[i].interface == Interface::Pwm;
        let to_come = || hard[chosen.len()..].iter().filter(|&&i| is_pwm(i));
        let mut channels: BTreeSet<(&str, Option<u32>)> = BTreeSet::new();
        for &i in to_come() {
            channels.extend(options[i].iter().map(|w| self.map(i, w.choice)).map(|m| (m.peripheral.as_str(), m.channel)));
        }
        let mut load: BTreeMap<&str, usize> = BTreeMap::new();
        for (&i, &k) in hard.iter().zip(chosen) {
            let m = self.map(i, options[i][k].choice);
            channels.retain(|(timer, channel)| *timer != m.peripheral || (m.channel.is_some() && *channel != m.channel));
            if is_pwm(i) {
                *load.entry(&m.peripheral).or_default() += 1;
            }
        }
        // The next output on a timer shares it with all that are there; the cheapest come first.
        let mut costs: Vec<usize> = Vec::new();
        for (timer, _) in channels {
            let there = load.entry(timer).or_default();
            costs.push(*there);
            *there += 1;
        }
        costs.sort();
        let outputs = to_come().count();
        if costs.len() < outputs { usize::MAX } else { costs[..outputs].iter().sum() }
    }

    fn reason(&self, options: &[Vec<Way>], taken: &[usize]) -> Failure {
        let needed = self.requests.iter().map(|r| function(self.def, r.interface).unwrap().roles.len() - r.open.len()).sum();
        let of_use = |pin: &usize| {
            let asked = |f: &&FunctionDef| self.requests.iter().any(|r| r.interface == f.interface);
            let reaches = |f: &FunctionDef| f.maps.iter().any(|m| m.pins.iter().any(|p| p.contains(pin)));
            !taken.contains(pin) && self.def.functions.iter().filter(asked).any(reaches)
        };
        let free = (0..self.def.pins.len()).filter(of_use).count();
        if needed > free {
            return Failure::TooMany { needed, free };
        }
        // Leave out one after the other as long as the rest still fails.
        let mut group = options.to_vec();
        for i in (0..group.len()).rev() {
            let saved = std::mem::take(&mut group[i]);
            if self.run(&group, usize::MAX, usize::MAX).is_some() {
                group[i] = saved;
            }
        }
        Failure::Conflict { requests: (0..group.len()).filter(|&i| !group[i].is_empty()).collect() }
    }
}

/// One role of a request that needs a pin of its own.
#[derive(Clone, Debug)]
struct Want {
    request: usize,
    role: usize,
    /// Best first.
    ways: Vec<(Choice, usize)>,
    /// Index into `ways`.
    got: usize,
}

fn wants(request: usize, way: &Way) -> impl Iterator<Item = Want> + '_ {
    let ways = |pins: &[usize]| pins.iter().map(|&p| (way.choice, p)).collect();
    way.pins.iter().enumerate().map(move |(role, pins)| Want { request, role, ways: ways(pins), got: 0 })
}

/// A growing matching of roles and pins.
#[derive(Clone, Debug, Default)]
struct Wires {
    wants: Vec<Want>,
    /// Pin to index into `wants`.
    owner: BTreeMap<usize, usize>,
}

impl Wires {
    /// Finds a pin for one more role; others may have to take another one for that.
    fn add(&mut self, request: usize, role: usize, ways: Vec<(Choice, usize)>) -> bool {
        self.wants.push(Want { request, role, ways, got: 0 });
        let fits = self.seek(self.wants.len() - 1, &mut BTreeSet::new());
        if !fits {
            self.wants.pop();
        }
        fits
    }

    /// Leaves the role with index `k` fewer ways than it had; others may have to move.
    fn narrow(&mut self, k: usize, ways: Vec<(Choice, usize)>) -> bool {
        let want = &mut self.wants[k];
        let had = want.ways[want.got].1;
        want.ways = ways;
        if let Some(way) = want.ways.iter().position(|(_, pin)| *pin == had) {
            want.got = way;
            return true;
        }
        self.owner.remove(&had);
        self.seek(k, &mut BTreeSet::new())
    }

    /// Adds plain inputs and outputs, of which each gets the pin that it likes best and whoever had
    /// that takes another one. Devices without a lock file have had the pins of this order from the
    /// start and keep them. `None`: that takes a pin of somebody else.
    fn with_plain(&self, plain: &[Want]) -> Option<Wires> {
        fn seek(all: &mut Wires, first: usize, k: usize, seen: &mut BTreeSet<usize>) -> bool {
            for way in 0..all.wants[k].ways.len() {
                let pin = all.wants[k].ways[way].1;
                let owner = all.owner.get(&pin).copied();
                if owner.is_some_and(|o| o < first) || !seen.insert(pin) {
                    continue;
                }
                if owner.is_none_or(|o| seek(all, first, o, seen)) {
                    all.owner.insert(pin, k);
                    all.wants[k].got = way;
                    return true;
                }
            }
            false
        }
        let (mut all, first) = (self.clone(), self.wants.len());
        for w in plain {
            all.wants.push(w.clone());
            let k = all.wants.len() - 1;
            if !seek(&mut all, first, k, &mut BTreeSet::new()) {
                return None;
            }
        }
        Some(all)
    }

    fn seek(&mut self, k: usize, seen: &mut BTreeSet<usize>) -> bool {
        // A pin that nobody has is better than one that somebody has to give up.
        if let Some(way) = self.wants[k].ways.iter().position(|(_, pin)| !self.owner.contains_key(pin)) {
            self.owner.insert(self.wants[k].ways[way].1, k);
            self.wants[k].got = way;
            return true;
        }
        for way in 0..self.wants[k].ways.len() {
            let pin = self.wants[k].ways[way].1;
            if !seen.insert(pin) {
                continue;
            }
            if self.seek(self.owner[&pin], seen) {
                self.owner.insert(pin, k);
                self.wants[k].got = way;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::*;

    fn map(pins: &[usize], peripheral: &str, channel: Option<u32>, remap: Option<(&str, u32)>) -> FunctionMap {
        FunctionMap {
            pins: pins.iter().map(|&p| vec![p]).collect(),
            peripheral: peripheral.into(),
            channel,
            remap: remap.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            attrs: BTreeMap::new(),
        }
    }

    fn chip() -> PartDef {
        PartDef {
            name: "M".into(),
            package: String::new(),
            version: String::new(),
            brief: String::new(),
            class: PartClass::Mcu,
            pins: (0..6).map(|i| PinDef::new(&format!("P{i}"), &i.to_string(), PinKind::Bidir)).collect(),
            ports: vec![],
            functions: vec![
                FunctionDef {
                    interface: Interface::I2c,
                    against: None,
                    roles: vec!["sda".into(), "scl".into()],
                    maps: vec![map(&[0, 1], "I2C1", None, Some(("I2C1", 0))), map(&[2, 3], "I2C1", None, Some(("I2C1", 1)))],
                },
                FunctionDef {
                    interface: Interface::Pwm,
                    against: None,
                    roles: vec!["out".into()],
                    maps: vec![
                        map(&[0], "TIM1", Some(1), Some(("TIM1", 0))),
                        map(&[2], "TIM1", Some(1), Some(("TIM1", 1))),
                        map(&[4], "TIM1", Some(2), Some(("TIM1", 0))),
                        map(&[5], "TIM2", Some(1), None),
                        map(&[3], "TIM2", Some(2), None),
                    ],
                },
                FunctionDef {
                    interface: Interface::Output,
                    against: None,
                    roles: vec!["pin".into()],
                    maps: (0..6).map(|i| map(&[i], "", None, None)).collect(),
                },
            ],
            footprints: vec![],
            body: Body::default(),
            ratings: Ratings::default(),
            needs: vec![],
            stimuli: vec![],
            params: Vec::new(),
            behavior: None,
            through: None,
            drivers: vec![],
            accessories: Vec::new(),
            mates: Vec::new(),
            off_board: false,
            plug: None,
            plug_pins: Vec::new(),
            plug_varies: None,
            analog: Vec::new(),
            mass_g: None,
            forgets: None,
            assumes: Vec::new(),
            fails: Vec::new(),
            tells_temperature: false,
            lens: None,
            screen: None,
            span: None,
        }
    }

    fn req(interface: Interface, label: &str) -> Request {
        Request { interface, label: label.into(), fixed: BTreeMap::new(), locked: None, open: vec![], unfit: vec![] }
    }

    #[test]
    fn moves_functions_out_of_each_others_way() {
        let def = chip();
        // Greedy would give I2C pins 0/1 and strand the output on whatever is
        // left; pin 0 is demanded by the output here, so I2C must move.
        let mut led = req(Interface::Output, "led");
        led.fixed.insert("pin".into(), 0);
        let got = assign(&def, &[req(Interface::I2c, "bus"), led], &[]).unwrap();
        assert_eq!(got.choices, [1, 0]);
    }

    /// A device without a lock file keeps the pins it has always had: on a chip with a line for each
    /// pin the last one asked for gets the first pin, and those before it move.
    #[test]
    fn plain_pins_are_dealt_out_as_ever() {
        let def = chip();
        let ask = |names: &[&str]| {
            let all: Vec<Request> = names.iter().map(|n| req(Interface::Output, n)).collect();
            assign(&def, &all, &[]).unwrap().choices
        };
        assert_eq!(ask(&["light", "key"]), [1, 0]);
        assert_eq!(ask(&["light", "key", "beep"]), [2, 1, 0]);
    }

    /// Pins A0, A1, A2, B0, B1, C0 share the lines 0, 1 and 2 that wake the chip.
    #[test]
    fn inputs_get_lines_of_their_own() {
        let mut def = chip();
        for (pin, name) in def.pins.iter_mut().zip(["A0", "A1", "A2", "B0", "B1", "C0"]) {
            pin.name = name.into();
        }
        let mut any = map(&[0], "", None, None);
        any.pins = vec![vec![0, 3, 5, 1, 4, 2]];
        any.attrs.insert("line-by-number".into(), 1);
        def.functions.push(FunctionDef { interface: Interface::Input, against: None, roles: vec!["pin".into()], maps: vec![any] });
        let keys = |n: usize| (0..n).map(|i| req(Interface::Input, &format!("key{i}"))).collect::<Vec<_>>();
        let pins = |all: &[Request], taken: &[usize]| {
            assign(&def, all, taken).unwrap().pins.into_iter().map(|p| def.pins[p[0].unwrap()].name.clone()).collect::<Vec<_>>()
        };
        let lines = |all: &[String]| all.iter().map(|p| p[1..].to_string()).collect::<BTreeSet<_>>().len();
        assert_eq!(lines(&pins(&keys(3), &[])), 3);
        // There are three lines, and the board that exists counts more.
        assert_eq!(lines(&pins(&keys(5), &[])), 3);
        let mut old = keys(2);
        old[0].locked = Some(vec![Some(0)]);
        old[1].locked = Some(vec![Some(5)]);
        assert_eq!(pins(&old, &[]), ["A0", "C0"]);
        old[1].locked = None;
        old[1].fixed.insert("pin".into(), 3);
        assert_eq!(pins(&old, &[]), ["A0", "B0"]);
        // One that may move goes out of the way of another one that may not.
        old.push(req(Interface::Input, "free"));
        assert_eq!(lines(&pins(&old, &[])), 2);
        // An output gives its pin away and takes the other one.
        let mut with_led = keys(2);
        with_led.push(req(Interface::Output, "led"));
        let got = pins(&with_led, &[1, 2, 5]);
        assert_eq!((lines(&got[..2]), got[2].len()), (2, 2), "{got:?}");
        assert_eq!(got.iter().collect::<BTreeSet<_>>().len(), 3, "{got:?}");
    }

    #[test]
    fn remap_fields_must_agree() {
        let def = chip();
        // Channel 1 on pin 2 needs TIM1 remap 1, channel 2 only exists with 0.
        let mut a = req(Interface::Pwm, "a");
        a.fixed.insert("out".into(), 2);
        let mut b = req(Interface::Pwm, "b");
        b.fixed.insert("out".into(), 4);
        assert_eq!(assign(&def, &[a, b], &[]), Err(Failure::Conflict { requests: vec![0, 1] }));
    }

    #[test]
    fn respects_lock_and_directly_wired_pins() {
        let def = chip();
        let mut r = req(Interface::Output, "led");
        r.locked = Some(vec![Some(5)]);
        assert_eq!(
            assign(&def, std::slice::from_ref(&r), &[]).unwrap(),
            Assignment { choices: vec![5], pins: vec![vec![Some(5)]], ..Default::default() }
        );
        assert_eq!(assign(&def, &[r], &[5, 0]).unwrap().choices, [1]);
        let mut sda = req(Interface::I2c, "bus");
        sda.fixed.insert("sda".into(), 4);
        assert_eq!(assign(&def, &[sda], &[]), Err(Failure::BadPins { request: 0 }));
        assert_eq!(assign(&def, &[req(Interface::Adc, "x")], &[]), Err(Failure::NoFunction { request: 0 }));
    }

    #[test]
    fn what_is_locked_moves_only_when_it_must() {
        let def = chip();
        let mut led = req(Interface::Output, "led");
        led.locked = Some(vec![Some(0)]);
        let mut lamp = req(Interface::Output, "lamp");
        lamp.locked = Some(vec![Some(2)]);
        // One of the two is in the way of the bus, whichever way it goes.
        let got = assign(&def, &[led.clone(), lamp.clone(), req(Interface::I2c, "bus")], &[]).unwrap();
        assert_eq!((got.moved.len(), got.choices[0] == 0 || got.choices[1] == 2), (1, true), "{got:?}");
        // With something else there is room for everybody.
        let got = assign(&def, &[led, lamp, req(Interface::Output, "x")], &[]).unwrap();
        assert_eq!((got.moved.as_slice(), &got.choices[..2]), ([].as_slice(), [0, 2].as_slice()));
    }

    #[test]
    fn pins_that_would_not_survive_are_left_alone() {
        let def = chip();
        let mut r = req(Interface::Output, "led");
        r.unfit = vec![0, 1, 2];
        assert_eq!(assign(&def, std::slice::from_ref(&r), &[]).unwrap().choices, [3]);
        r.fixed.insert("pin".into(), 1);
        assert_eq!(assign(&def, &[r], &[]).unwrap().choices, [1]);
    }

    #[test]
    fn names_what_really_conflicts() {
        let def = chip();
        let two = [req(Interface::I2c, "a"), req(Interface::Output, "led"), req(Interface::I2c, "b")];
        assert_eq!(assign(&def, &two, &[]), Err(Failure::Conflict { requests: vec![0, 2] }));
        let seven: Vec<Request> = (0..7).map(|i| req(Interface::Output, &i.to_string())).collect();
        assert_eq!(assign(&def, &seven, &[]), Err(Failure::TooMany { needed: 7, free: 6 }));
    }

    /// A chip whose signals choose their pins one by one.
    fn free_chip() -> PartDef {
        let mut def = chip();
        def.functions[0].maps = vec![
            FunctionMap { pins: vec![vec![0, 2], vec![1, 3]], ..map(&[], "I2C1", None, None) },
            FunctionMap { pins: vec![vec![2, 4], vec![2, 3, 5]], ..map(&[], "I2C2", None, None) },
        ];
        def.functions[1].maps = vec![
            FunctionMap { pins: vec![vec![0, 3]], ..map(&[], "TIM1", Some(1), None) },
            FunctionMap { pins: vec![vec![0, 1, 5]], ..map(&[], "TIM1", Some(2), None) },
            FunctionMap { pins: vec![vec![4, 2]], ..map(&[], "TIM2", Some(1), None) },
        ];
        def.functions[2].maps = vec![FunctionMap { pins: vec![(0..6).collect()], ..map(&[], "", None, None) }];
        def
    }

    #[test]
    fn signals_choose_one_by_one() {
        let def = free_chip();
        let bus = req(Interface::I2c, "bus");
        // Both signals like what stands first; with pin 0 gone the first one moves alone.
        assert_eq!(assign(&def, std::slice::from_ref(&bus), &[]).unwrap().pins, [[Some(0), Some(1)]]);
        assert_eq!(assign(&def, std::slice::from_ref(&bus), &[0]).unwrap().pins, [[Some(2), Some(1)]]);
        // One way serves any number of plain outputs, each on a pin of its own.
        let outs: Vec<Request> = (0..6).map(|i| req(Interface::Output, &i.to_string())).collect();
        assert_eq!(assign(&def, &outs, &[]).unwrap().pins, [0, 1, 2, 3, 4, 5].map(|p| [Some(p)]));
        // The lock file holds pins that are not the favourites.
        let locked = Request { locked: Some(vec![Some(2), Some(3)]), ..bus.clone() };
        let got = assign(&def, &[locked, req(Interface::Output, "led")], &[]).unwrap();
        assert_eq!((got.pins, got.moved), (vec![vec![Some(2), Some(3)], vec![Some(0)]], vec![]));
        // Two buses fill all but two pins, whatever they would like best.
        let got = assign(&def, &[bus.clone(), Request { label: "b".into(), ..bus.clone() }], &[]).unwrap();
        let mut all = got.pins.concat();
        all.sort();
        all.dedup();
        assert_eq!((all.len(), got.choices), (4, vec![0, 1]));
        // Nobody gets a pin that would not survive while there is another for that signal.
        let weak = Request { unfit: vec![0], ..bus };
        assert_eq!(assign(&def, &[weak], &[]).unwrap().pins, [[Some(2), Some(1)]]);
    }

    #[test]
    fn a_role_that_leads_nowhere_gets_no_pin() {
        let def = free_chip();
        let open = |label: &str, role: usize| Request { open: vec![role], ..req(Interface::I2c, label) };
        let led = || req(Interface::Output, "led");
        // Its pin is there for others; the signal that is used has the pin that it likes best.
        let outs: Vec<Request> = (0..5).map(|i| req(Interface::Output, &i.to_string())).collect();
        let got = assign(&def, &[vec![open("bus", 1)], outs].concat(), &[]).unwrap();
        assert_eq!(got.pins[0], [Some(0), None]);
        // Two of them do not take each other's place.
        let got = assign(&def, &[open("a", 1), open("b", 0), led()], &[]).unwrap();
        assert!(got.pins[0][0].is_some() && got.pins[0][1].is_none() && got.pins[1][0].is_none() && got.pins[1][1].is_some(), "{got:?}");
        // A lock file of before names a pin for it: the rest stays, and nothing has moved.
        let old = Request { locked: Some(vec![Some(2), Some(3)]), ..open("bus", 1) };
        let got = assign(&def, &[old, led()], &[]).unwrap();
        assert_eq!((&got.pins[0][..], &got.moved[..]), (&[Some(2), None][..], &[][..]));
        // The other way round: it is wired now, and the one that was there stays.
        let now = Request { locked: Some(vec![Some(2), None]), ..req(Interface::I2c, "bus") };
        let got = assign(&def, &[now, led()], &[]).unwrap();
        assert!(got.pins[0][0] == Some(2) && got.pins[0][1].is_some() && got.moved.is_empty(), "{got:?}");
    }

    /// Any answer is checked against trying everything.
    #[test]
    fn agrees_with_exhaustive_search() {
        let mut seed = 7u64;
        let mut below = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for round in 0..3000 {
            let mut def = if round % 2 == 0 { chip() } else { free_chip() };
            for f in &mut def.functions {
                f.maps.truncate(1 + below(f.maps.len() as u64) as usize);
            }
            let kinds = [Interface::I2c, Interface::Pwm, Interface::Pwm, Interface::Output, Interface::Output];
            let mut rs: Vec<Request> = (0..1 + below(5)).map(|i| req(kinds[below(5) as usize], &i.to_string())).collect();
            for r in &mut rs {
                if below(4) == 0 {
                    let f = function(&def, r.interface).unwrap();
                    let m = &f.maps[below(f.maps.len() as u64) as usize];
                    r.locked = Some(m.pins.iter().map(|p| Some(p[below(p.len() as u64) as usize])).collect());
                }
            }
            // Every map with every pick of pins.
            type Pick<'a> = (&'a FunctionMap, Vec<usize>);
            let maps: Vec<Vec<Pick>> = rs
                .iter()
                .map(|r| {
                    let all = function(&def, r.interface).unwrap().maps.iter().flat_map(|m| {
                        let start = vec![Vec::new()];
                        let picks = m.pins.iter().fold(start, |done: Vec<Vec<usize>>, role| {
                            done.iter().flat_map(|d| role.iter().map(|&p| [d.as_slice(), &[p]].concat())).collect()
                        });
                        picks.into_iter().map(move |p| (m, p))
                    });
                    all.collect()
                })
                .collect();
            let fits = |a: &Pick, b: &Pick| compatible(a.0, b.0) && !a.1.iter().any(|p| b.1.contains(p));
            let sound = |a: &Pick| a.1.iter().enumerate().all(|(i, p)| !a.1[..i].contains(p));
            let mut best: Option<(usize, usize)> = None;
            let total: usize = maps.iter().map(|m| m.len()).product();
            for mut n in 0..total {
                let pick: Vec<&Pick> = maps
                    .iter()
                    .map(|m| {
                        let k = n % m.len();
                        n /= m.len();
                        &m[k]
                    })
                    .collect();
                if (0..pick.len()).all(|i| sound(pick[i]) && (0..i).all(|j| fits(pick[i], pick[j]))) {
                    let moved =
                        pick.iter().zip(&rs).filter(|(m, r)| r.locked.as_ref().is_some_and(|l| !l.iter().flatten().eq(&m.1))).count();
                    let shares = |i: usize, j: usize| {
                        rs[i].interface == Interface::Pwm
                            && rs[j].interface == Interface::Pwm
                            && pick[i].0.peripheral == pick[j].0.peripheral
                    };
                    let shared = (0..pick.len()).map(|i| (0..i).filter(|&j| shares(i, j)).count()).sum();
                    best = Some(best.map_or((moved, shared), |b| b.min((moved, shared))));
                }
            }
            match (assign(&def, &rs, &[]), best) {
                (Ok(a), Some((least, shared))) => {
                    let pick = |i: usize| {
                        (&function(&def, rs[i].interface).unwrap().maps[a.choices[i]], a.pins[i].iter().flatten().copied().collect())
                    };
                    let pick: Vec<Pick> = (0..rs.len()).map(pick).collect();
                    assert!((0..pick.len()).all(|i| maps[i].contains(&pick[i]) && sound(&pick[i])), "round {round}: {a:?}");
                    assert!((0..pick.len()).all(|i| (0..i).all(|j| fits(&pick[i], &pick[j]))), "round {round}: {a:?}");
                    assert!(a.moved.len() == least || least > 2, "round {round}: {a:?}, {least}");
                    assert!(a.shared.len() == shared || least > 0, "round {round}: {a:?}, {shared}");
                }
                (Err(_), None) => {}
                (a, b) => panic!("round {round}: {a:?} {b:?} {rs:?}"),
            }
        }
    }

    #[test]
    fn one_peripheral_without_channels_serves_one_function() {
        let def = chip();
        let e = assign(&def, &[req(Interface::I2c, "a"), req(Interface::I2c, "b")], &[]);
        assert!(matches!(e, Err(Failure::Conflict { .. })), "{e:?}");
    }
}
