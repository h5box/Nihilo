//! Whether a net that the bounds of the proof let have a voltage really gets one.
//!
//! The bounds count every way with the most that it can carry: a transistor, a diode or a pin counts as firm whatever hangs
//! behind it. Here a small circuit is solved as it is, with currents, for every place that contacts, pins and supplies can
//! be in: resistors divide, transistors pull down as well, and what feeds a gate is what feeds its source. If the net stays
//! where the stop has to bring it each time, nobody can say that it does not, and nobody has proved that it does: a pin may be
//! between high and low, and a transistor may stay as it was.

use super::*;

/// Ohms of a closed contact, a supply, and a transistor that is fully on.
const FIRM_OHMS: f64 = 0.01;
/// So many places times the cube of the nodes are tried at the most: about a second. Our own choice.
const TRIES: f64 = 3e7;
/// Rounds until the states of transistors and diodes agree with the voltages.
const AGREE: usize = 200;
/// From here on one state changes at a time.
const HASTE: usize = 40;
/// Rounds that a regulator is on at first, whatever its input has. In the end it has to agree like everything else.
const COMES_UP: usize = 10;

/// Something that conducts between two nodes or does not.
struct Arc {
    from: usize,
    to: usize,
    /// Volts that it adds on the way.
    adds: f64,
    /// Current goes backwards as well.
    both: bool,
    diode: Option<Drop>,
    valves: Vec<usize>,
    /// One that somebody else opens and closes: its number among the choices.
    choice: Option<usize>,
    fed: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Is {
    Off,
    On,
    /// The source of the transistor of this valve follows its gate, and that end is held there.
    Follows(usize),
}

impl Circuit {
    /// The highest voltage that a node has for any place of contacts, pins and supplies, or the lowest for `Side::Down`. None if there
    /// are too many of them, or something is in the circuit that this does not know.
    pub(super) fn reached_by(&self, m: &Machine, at: usize, side: Side) -> Option<f64> {
        let near = self.has_a_say(at);
        let matters = |n: usize| near.contains(&n);
        let known = |v: &usize| matches!(self.valves[*v].kind, ValveKind::Above | ValveKind::Below | ValveKind::Coil);
        if self.adrift.iter().any(|n| matters(*n)) || self.resistors.iter().any(|r| r.low.is_some() && r.ends.iter().any(|n| matters(*n))) {
            return None;
        }
        // How much a program lets through nobody knows here.
        if self.unknown.iter().flatten().any(|n| matters(*n) && !self.sure.contains(n)) {
            return None;
        }
        let mut places: Vec<usize> = Vec::new();
        let mut arcs: Vec<Arc> = Vec::new();
        for (i, w) in self.ways[0].iter().enumerate().filter(|(_, w)| matters(w.from) || matters(w.to)) {
            if !w.valves.iter().all(known) {
                return None;
            }
            let back = |other: &Way| {
                (other.from, other.to, other.add, other.part) == (w.to, w.from, w.add, w.part)
                    && other.valves == w.valves
                    && other.diode.is_none()
            };
            let pair = w.diode.is_none() && self.ways[0].iter().any(back);
            // The second of two that belong together.
            if pair && self.ways[0][..i].iter().any(back) {
                continue;
            }
            let supplies = w.valves.is_empty() && w.diode.is_none();
            if supplies && !pair && w.add == 0.0 {
                let elements = &m.design(w.part.0).parts[w.part.1].elements;
                if elements.iter().any(|e| matches!(e.kind, ElementKind::Load | ElementKind::Supply | ElementKind::Battery)) {
                    continue;
                }
                return None;
            }
            // A contact is open or closed, a supply on or off.
            let choice = (supplies && w.add >= 0.0).then(|| {
                places.push(2);
                places.len() - 1
            });
            // A supply takes current as well, or a load beside it does.
            let both = pair || supplies && w.add > 0.0;
            arcs.push(Arc {
                from: w.from,
                to: w.to,
                adds: w.add,
                both,
                diode: w.diode,
                valves: w.valves.clone(),
                choice,
                fed: w.fed.clone(),
            });
        }
        let mut pins: Vec<(&Source, Option<usize>)> = Vec::new();
        for s in self.sources.iter().filter(|s| matters(s.at)) {
            if !s.valve.iter().all(known) || !s.low.is_empty() || !s.high.is_empty() || s.least > 0.0 {
                return None;
            }
            let choice = s.valve.is_none().then(|| {
                // High, low or nothing; an open drain is never high.
                places.push(if s.most.is_some() { 3 } else { 2 });
                places.len() - 1
            });
            pins.push((s, choice));
        }
        let tries = places.iter().map(|n| *n as f64).product::<f64>() * (near.len() as f64 + 1.0).powi_(3);
        if tries > TRIES {
            return None;
        }
        let nodes: Vec<usize> = [GROUND].into_iter().chain(near.iter().copied()).collect();
        let sign = if side == Side::Up { 1.0 } else { -1.0 };
        let mut far = f64::NEG_INFINITY;
        let mut now = vec![0; places.len()];
        loop {
            for first in [Is::Off, Is::On] {
                far = far.max(sign * self.solved(&arcs, &pins, &now, first, &nodes)?[at]);
            }
            let Some(next) = (0..places.len()).find(|i| now[*i] + 1 < places[*i]) else { return Some(sign * far) };
            now[..next].fill(0);
            now[next] += 1;
        }
    }

    /// The nodes that can have a say in what a node has, without ground.
    fn has_a_say(&self, at: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::from([at]);
        let mut queue = vec![at];
        while let Some(n) = queue.pop() {
            let mut next: Vec<usize> = Vec::new();
            let mut valves: Vec<usize> = Vec::new();
            next.extend(self.resistors.iter().filter(|r| r.ends.contains(&n)).flat_map(|r| r.ends));
            for w in self.ways[0].iter().filter(|w| [w.from, w.to].contains(&n)) {
                next.extend([w.from, w.to].iter().chain(&w.fed));
                valves.extend(&w.valves);
            }
            for s in self.sources.iter().filter(|s| s.at == n) {
                next.extend(&s.fed);
                valves.extend(&s.valve);
            }
            next.extend(valves.iter().map(|v| &self.valves[*v]).flat_map(|v| [v.gate, v.source]));
            queue.extend(next.into_iter().filter(|k| *k != GROUND && seen.insert(*k)));
        }
        seen
    }

    /// The voltages for one place of everything. None if they do not settle.
    fn solved(&self, arcs: &[Arc], pins: &[(&Source, Option<usize>)], place: &[usize], first: Is, nodes: &[usize]) -> Option<Vec<f64>> {
        let n = self.names.len();
        let of = |n: usize| nodes.binary_search(&n).unwrap_or_default();
        let resistors: Vec<&Resistor> = self.resistors.iter().filter(|r| r.ends.iter().all(|n| nodes.contains(n))).collect();
        let mut volts = vec![0.0; n];
        let mut is: Vec<Is> = arcs.iter().map(|a| if a.choice.is_some() || a.diode.is_some() { Is::Off } else { first }).collect();
        let mut drops: Vec<f64> = arcs.iter().map(|a| a.diode.map_or(0.0, |d| d.volts(1e-3) - d.cold)).collect();
        // A regulator may hold itself on: it is on until what it feeds has had time to come up.
        let mut gives: Vec<Option<f64>> = pins
            .iter()
            .map(|(s, _)| s.valve.and(s.most).map(|most| most.max(s.cap)).filter(|v| first == Is::On && v.is_finite()))
            .collect();
        // What comes through a transistor whose source follows its gate.
        let mut through = vec![0.0; arcs.len()];
        for round in 0..AGREE {
            let mut net = Net::new(nodes.len());
            for r in &resistors {
                // The output of a chip has the resistance of its package here, which the bounds take for less.
                let siemens = 1.0 / if r.holds { r.ohms } else { r.ohms * SCATTERS };
                net.join(of(r.ends[0]), of(r.ends[1]), siemens);
                net.join(of(r.ends[1]), of(r.ends[0]), siemens);
            }
            let firm = 1.0 / FIRM_OHMS;
            net.hold(GROUND, 0.0, firm / FIRM_OHMS);
            for (((a, is), drop), amps) in arcs.iter().zip(&is).zip(&drops).zip(&through) {
                match is {
                    Is::Off => {}
                    Is::On => {
                        net.join(of(a.from), of(a.to), firm);
                        net.join(of(a.to), of(a.from), firm);
                        let amps = firm * (a.adds - drop);
                        net.held[of(a.to)].1 += amps;
                        net.held[of(a.from)].1 -= amps;
                    }
                    Is::Follows(v) => {
                        let v = &self.valves[*v];
                        net.hold(of(v.source), self.level(v, &volts), firm);
                        net.held[of(if v.source == a.to { a.from } else { a.to })].1 -= amps;
                    }
                }
            }
            for ((s, _), volts) in pins.iter().zip(&gives) {
                if let Some(volts) = volts {
                    net.hold(of(s.at), *volts, firm);
                }
            }
            let few = net.volts()?;
            let mut after = vec![0.0; n];
            nodes.iter().zip(few).for_each(|(k, volts)| after[*k] = volts);
            let mut same = after.iter().zip(&volts).all(|(a, b)| (a - b).abs() < 1e-6);
            for ((a, is), amps) in arcs.iter().zip(&is).zip(&mut through) {
                let next = match is {
                    Is::Follows(v) => (self.level(&self.valves[*v], &volts) - after[self.valves[*v].source]) * firm,
                    _ => 0.0,
                };
                same &= (next - *amps).abs() < 1e-6;
                *amps = if a.valves.is_empty() { 0.0 } else { (*amps + next) / 2.0 };
            }
            volts = after;
            for (i, a) in arcs.iter().enumerate() {
                if let (Some(d), Is::On) = (a.diode, is[i]) {
                    let amps = (volts[a.from] + a.adds - drops[i] - volts[a.to]) * firm;
                    let drop = d.volts(amps.max(1e-9)) - d.cold;
                    same &= (drop - drops[i]).abs() < 1e-4;
                    drops[i] = (drops[i] + drop) / 2.0;
                }
            }
            for ((s, choice), gives) in pins.iter().zip(&mut gives) {
                let next = self.pin(s, choice.map(|c| place[c]), &volts, *gives);
                if next.is_none() && gives.is_some() && s.valve.is_some() && first == Is::On && round < COMES_UP {
                    same = false;
                    continue;
                }
                same &= next.is_some() == gives.is_some() && (next.unwrap_or(0.0) - gives.unwrap_or(0.0)).abs() < 1e-6;
                *gives = next;
            }
            for (i, a) in arcs.iter().enumerate() {
                let next = self.state(a, a.choice.map(|c| place[c]), &volts, drops[i], is[i]);
                if next != is[i] {
                    (is[i], same) = (next, false);
                    if round > HASTE {
                        break;
                    }
                }
            }
            if same {
                return Some(volts);
            }
        }
        None
    }

    /// What the source of a transistor comes to at the most, or for a P channel at the least.
    fn level(&self, v: &Valve, volts: &[f64]) -> f64 {
        volts[v.gate] + if v.kind == ValveKind::Below { v.threshold } else { -v.threshold }
    }

    /// What a pin holds its net at.
    fn pin(&self, s: &Source, place: Option<usize>, volts: &[f64], now: Option<f64>) -> Option<f64> {
        let fed = s.fed.iter().map(|n| volts[*n]).fold(0.0, f64::max);
        let high = s.most.map(|most| most.max(fed).min(s.cap));
        let alive = s.fed.is_empty() || fed > ASLEEP;
        match (place, s.valve) {
            // A regulator only pushes.
            (_, Some(v)) => {
                let v = &self.valves[v];
                high.filter(|high| alive && volts[v.gate] - volts[v.source] > v.threshold && (now.is_some() || volts[s.at] < *high))
                    .filter(|high| now.is_none() || volts[s.at] <= *high + SAME)
            }
            (Some(1), _) => alive.then_some(0.0),
            (Some(2), _) => high.filter(|_| alive),
            _ => None,
        }
    }

    fn state(&self, a: &Arc, place: Option<usize>, volts: &[f64], drop: f64, is: Is) -> Is {
        let alive = a.fed.is_empty() || a.fed.iter().any(|n| volts[*n] > ASLEEP);
        if place == Some(0) || !alive {
            return Is::Off;
        }
        let forwards = volts[a.from] + a.adds - drop - volts[a.to];
        for v in a.valves.iter().map(|v| (v, &self.valves[*v])) {
            let (i, v) = v;
            let beyond = volts[v.gate] - volts[v.source];
            let on = match v.kind {
                ValveKind::Coil => beyond.abs() > v.threshold,
                ValveKind::Below => -beyond > v.threshold,
                _ => beyond > v.threshold,
            };
            let other = if v.source == a.to { a.from } else { a.to };
            let ways = [a.from, a.to].contains(&v.source) && v.kind != ValveKind::Coil && v.source != GROUND;
            // Beyond this level the other end no longer brings the source.
            let brings = match v.kind {
                ValveKind::Below => volts[other] < self.level(v, volts) - SAME,
                _ => volts[other] > self.level(v, volts) + SAME,
            };
            let carries = a.both || (v.source == a.to) == (v.kind != ValveKind::Below);
            match is {
                Is::Follows(k) if k == *i && ways && brings && carries => {
                    // Whether something else holds the source beyond it already.
                    let held = volts[v.source] - self.level(v, volts);
                    let past = if v.kind == ValveKind::Below { -held } else { held };
                    return if past > SAME { Is::Off } else { is };
                }
                _ if !on && is == Is::On && ways && brings && carries => return Is::Follows(*i),
                _ if !on => return Is::Off,
                _ => {}
            }
        }
        if a.both || forwards > 0.0 || is == Is::On && forwards >= -1e-9 { Is::On } else { Is::Off }
    }
}
