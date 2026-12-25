//! What an undisturbed run says about when an attack hurts.

use super::device::Wires;
use nihilo_ir::*;

/// A moment in the traffic of a bus.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// `acknowledge of 0x44 read`
    pub what: String,
    /// `start`, `address`, `acknowledge`, `data`, `end`, `stop`
    pub phase: &'static str,
    pub at: f64,
}

/// A crossing of the middle between low and high.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    at: f64,
    rises: bool,
}

fn edges(w: &Wave, middle: f64) -> Vec<Edge> {
    let mut out: Vec<Edge> = Vec::new();
    for p in w.pieces().flat_map(|(_, piece)| piece.windows(2)) {
        let ((t0, v0), (t1, v1)) = (p[0], p[1]);
        if (v0 < middle) != (v1 < middle) {
            out.push(Edge { at: t0 + (t1 - t0) * (middle - v0) / (v1 - v0), rises: v1 > v0 });
        }
    }
    out
}

/// One transfer from start to stop (or to the next start) as it was on the wires.
#[derive(Clone, Debug, Default, PartialEq)]
struct Transfer {
    start: f64,
    /// Middle of the high time of every clock.
    clocks: Vec<f64>,
    bits: Vec<bool>,
    stop: Option<f64>,
}

impl Transfer {
    fn end(&self) -> f64 {
        self.stop.or(self.clocks.last().copied()).unwrap_or(self.start)
    }

    /// The first byte: address and direction.
    fn address(&self) -> Option<u8> {
        let first = self.bits.get(..8)?;
        Some(first.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit)))
    }

    /// Clocks at which the target holds the data line low, and goes on to do so with
    /// the next one: whoever stops the transfer here finds the line taken.
    fn holds(&self) -> impl Iterator<Item = f64> + '_ {
        let reads = self.address().is_some_and(|byte| byte & 1 == 1);
        let low = |i: usize| i % 9 != 8 && self.bits.get(i) == Some(&false);
        (9..self.clocks.len()).filter(move |i| reads && low(*i) && low(i + 1)).map(|i| self.clocks[i])
    }

    fn held(&self) -> Option<f64> {
        self.holds().next()
    }

    fn moments(&self) -> Vec<Moment> {
        let Some(byte) = self.address() else { return Vec::new() };
        let to = format!("0x{:02x} {}", byte >> 1, if byte & 1 == 1 { "read" } else { "write" });
        // The last whole byte's acknowledge.
        let last = self.clocks.len() / 9 * 9;
        let all = [
            ("start", Some(self.start)),
            ("address", self.clocks.get(3).copied()),
            ("acknowledge", self.clocks.get(8).copied()),
            ("data", self.held().or(self.clocks.get(12).copied())),
            ("end", self.clocks.get(last.wrapping_sub(1)).copied().filter(|_| last > 9)),
            ("stop", self.stop),
        ];
        all.into_iter().filter_map(|(phase, at)| Some(Moment { what: format!("{phase} of {to}"), phase, at: at? })).collect()
    }
}

fn transfers(sda: &Wave, scl: &Wave, middle: f64) -> Vec<Transfer> {
    let mut all: Vec<(Edge, bool)> = edges(sda, middle).into_iter().map(|e| (e, true)).collect();
    all.extend(edges(scl, middle).into_iter().map(|e| (e, false)));
    all.sort_by(|a, b| a.0.at.total_cmp(&b.0.at));
    let level = |w: &Wave| w.points.first().is_none_or(|p| p.1 >= middle);
    let (mut data, mut clock) = (level(sda), level(scl));
    let mut out = Vec::new();
    let mut open: Option<Transfer> = None;
    let mut rose = 0.0;
    for (e, is_data) in all {
        if is_data {
            data = e.rises;
            if clock && !e.rises {
                out.extend(open.replace(Transfer { start: e.at, ..Transfer::default() }));
            } else if clock && let Some(mut t) = open.take() {
                t.stop = Some(e.at);
                out.push(t);
            }
        } else {
            clock = e.rises;
            if e.rises {
                rose = e.at;
                if let Some(t) = &mut open {
                    t.bits.push(data);
                }
            } else if let Some(t) = &mut open
                && t.clocks.len() < t.bits.len()
            {
                t.clocks.push((rose + e.at) / 2.0);
            }
        }
    }
    out.extend(open);
    // The clock also rises for a stop or a new start, which is no bit.
    out.iter_mut().for_each(|t| t.bits.truncate(t.clocks.len()));
    out
}

/// What there is to disturb on a bus: the moments of the first transfer of every
/// kind.
pub fn hurts(w: &Wires, waves: &[Wave]) -> Vec<Moment> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for t in traffic(w, waves) {
        let Some(address) = t.address().filter(|a| !seen.contains(a)) else { continue };
        seen.push(address);
        out.extend(t.moments());
    }
    out
}

fn traffic(w: &Wires, waves: &[Wave]) -> Vec<Transfer> {
    let wave = |net| waves.iter().find(|x| x.net == net);
    let (Some(sda), Some(scl)) = (wave(w.sda), wave(w.scl)) else { return Vec::new() };
    let high = sda.points.iter().map(|p| p.1).fold(0.0, f64::max);
    if high < 0.5 {
        return Vec::new();
    }
    // Nobody can read what is not there completely.
    let torn = |t: &Transfer| sda.gaps().chain(scl.gaps()).any(|(from, to)| from < t.end() && to > t.start);
    let mut all = transfers(sda, scl, high / 2.0);
    all.retain(|t| !torn(t));
    all
}

/// Addresses of targets that are being read, and when they hold the data line low.
pub fn holds(w: &Wires, waves: &[Wave]) -> Vec<(u8, f64)> {
    traffic(w, waves).iter().flat_map(|t| t.holds().map(|at| (t.address().unwrap_or(0) >> 1, at)).collect::<Vec<_>>()).collect()
}

/// Middle of the longest time in which no bus does anything.
pub fn quiet(buses: &[Wires], waves: &[Wave], seconds: f64) -> f64 {
    let mut busy: Vec<(f64, f64)> = buses.iter().flat_map(|w| traffic(w, waves)).map(|t| (t.start, t.end())).collect();
    let on_a_bus = |w: &&Wave| buses.iter().any(|b| w.net == b.sda || w.net == b.scl);
    busy.extend(waves.iter().filter(on_a_bus).flat_map(Wave::gaps));
    busy.push((seconds, seconds));
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut longest, mut middle, mut free) = (0.0, seconds / 2.0, 0.0f64);
    for (from, to) in busy {
        if from - free > longest {
            (longest, middle) = (from - free, (from + free) / 2.0);
        }
        free = free.max(to);
    }
    middle
}

/// Seconds after power-up at which parts wake up.
pub fn events(d: &Design, waves: &[Wave], rails: &[NetId]) -> Vec<f64> {
    let mut out = Vec::new();
    for net in rails {
        let Some(w) = waves.iter().find(|w| w.net == *net) else { continue };
        for (r, _) in d.pins_on(*net) {
            if let Some(b) = d.def(r.part).behavior.as_ref().filter(|b| b.supply == Some(r.pin)) {
                out.extend(w.points.iter().find(|p| p.1 >= b.supply_on).map(|p| p.0));
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// How long the supply may be gone until the net that most parts live on has fallen
/// to a level: name of the net, level, seconds.
pub fn decay(d: &Design, waves: &[Wave], rails: &[NetId]) -> Vec<(String, f64, f64)> {
    let lives =
        |net: &NetId| d.pins_on(*net).filter(|(r, _)| d.def(r.part).behavior.as_ref().is_some_and(|b| b.supply == Some(r.pin))).count();
    let Some(net) = rails.iter().copied().max_by_key(|n| (lives(n), std::cmp::Reverse(*n))) else { return Vec::new() };
    let (Some(w), Some(nominal)) = (waves.iter().find(|w| w.net == net), d.nets[net].least_volts()) else { return Vec::new() };
    falls_to(w, &levels(d, net, nominal)).into_iter().map(|(level, at)| (d.nets[net].name.clone(), level, at)).collect()
}

/// When a falling supply reaches each level for the first time.
pub fn falls_to(w: &Wave, levels: &[f64]) -> Vec<(f64, f64)> {
    let reach = |level: f64| {
        w.points.windows(2).find(|p| p[0].1 >= level && p[1].1 < level).map(|p| {
            let ((t0, v0), (t1, v1)) = (p[0], p[1]);
            (level, t0 + (t1 - t0) * (v0 - level) / (v0 - v1))
        })
    };
    levels.iter().filter_map(|l| reach(*l)).collect()
}

/// Levels of a supply at which parts start and stop, and some between.
pub fn levels(d: &Design, net: NetId, nominal: f64) -> Vec<f64> {
    let mut out: Vec<f64> = [0.9, 0.5, 0.25, 0.08].iter().map(|s| s * nominal).collect();
    for (r, _) in d.pins_on(net) {
        if let Some(b) = d.def(r.part).behavior.as_ref().filter(|b| b.supply == Some(r.pin)) {
            // Just enough to go on, and just too little.
            out.extend([b.supply_on.max(b.supply_off) * 1.05, b.supply_on.min(b.supply_off) * 0.95]);
        }
    }
    out.retain(|v| *v > 0.0 && *v < nominal);
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup_by(|a, b| (*b - *a) < 0.04 * nominal);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws both lines from bits: `s` start, `p` stop, `0` and `1`.
    fn draw(text: &str) -> (Wave, Wave) {
        let (mut sda, mut scl) = (vec![(0.0, 3.3)], vec![(0.0, 3.3)]);
        let mut t = 1.0;
        let set = |w: &mut Vec<(f64, f64)>, t: f64, high: bool| {
            let last = w.last().unwrap().1;
            let to = if high { 3.3 } else { 0.0 };
            if last != to {
                w.extend([(t, last), (t + 0.01, to)]);
            }
        };
        for c in text.chars() {
            match c {
                's' => {
                    set(&mut sda, t, true);
                    set(&mut scl, t + 0.1, true);
                    set(&mut sda, t + 0.2, false);
                    set(&mut scl, t + 0.4, false);
                }
                'p' => {
                    set(&mut sda, t, false);
                    set(&mut scl, t + 0.2, true);
                    set(&mut sda, t + 0.4, true);
                }
                _ => {
                    set(&mut sda, t, c == '1');
                    set(&mut scl, t + 0.2, true);
                    set(&mut scl, t + 0.6, false);
                }
            }
            t += 1.0;
        }
        sda.push((t, 3.3));
        scl.push((t, 3.3));
        (Wave::new(0, sda), Wave::new(1, scl))
    }

    #[test]
    fn finds_the_moments_of_a_transfer() {
        // Write 0xfd to 0x44, then read two bytes without a stop in between.
        let (sda, scl) = draw(&format!("s{}0{}0s{}0{}0{}1p", "10001000", "11111101", "10001001", "01010101", "00001111"));
        let t = transfers(&sda, &scl, 1.65);
        assert_eq!(t.iter().map(|t| (t.address().unwrap(), t.bits.len())).collect::<Vec<_>>(), [(0x88, 18), (0x89, 27)]);
        assert!(t[0].stop.is_none() && t[1].stop.is_some());
        let m = t[1].moments();
        let shown: Vec<_> = m.iter().map(|m| (m.what.as_str(), m.at.round())).collect();
        let expected = [
            ("start of 0x44 read", 20.0),
            ("address of 0x44 read", 24.0),
            ("acknowledge of 0x44 read", 29.0),
            // The first two zeros in a row are in the second byte.
            ("data of 0x44 read", 39.0),
            ("end of 0x44 read", 47.0),
            ("stop of 0x44 read", 48.0),
        ];
        assert_eq!(shown, expected);
        let held: Vec<f64> = t[1].holds().map(f64::round).collect();
        assert_eq!(held, [39.0, 40.0, 41.0]);
        assert_eq!(t[0].holds().count(), 0, "in a write the processor holds the line");
    }

    /// The same transfer three times; of the clock of the second one little is left.
    #[test]
    fn what_was_thinned_out_is_no_traffic() {
        let one = format!("s{}0p", "10001000");
        let (sda, mut scl) = draw(&format!("{one}{one}{one}"));
        let inside = |t: f64| scl.points.partition_point(|p| p.0 < t);
        let stretch = (inside(16.0), inside(17.5));
        scl.pulses = Some(nihilo_ir::Pulses { step: 1.0, stretches: vec![stretch] });
        let wires = Wires { name: "bus".into(), sda: 0, scl: 1, hertz: 1.0 };
        let waves = [sda, scl];
        let starts: Vec<f64> = traffic(&wires, &waves).iter().map(|t| t.start.round()).collect();
        assert_eq!(starts, [1.0, 23.0]);
        // Nobody knows that nothing happens there.
        let gap = waves[1].gaps().next().unwrap();
        let middle = quiet(&[wires], &waves, 34.0);
        assert!(middle < gap.0 || middle > gap.1, "{middle} is within {gap:?}");
    }

    #[test]
    fn falling_supply() {
        let w = Wave::new(0, vec![(0.0, 3.3), (1.0, 3.3), (2.0, 0.0)]);
        assert_eq!(falls_to(&w, &[3.3, 1.65, -1.0]), [(3.3, 1.0), (1.65, 1.5)]);
    }
}
