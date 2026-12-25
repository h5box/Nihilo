//! Two records of the same firmware beside each other.

use super::record::{Kind, Record, What};

/// Looks at which a misfit is averaged.
const LOOKS: usize = 1000;
/// Nothing counts for more than this many times the resolution of the record.
const MOST: f64 = 10.0;

/// Of the clock in the box, seconds. A program starts again after the last thing that it did before.
const TICK: f64 = 1e-6;

/// What one channel said, on the clock of the replay.
#[derive(Clone, Debug, Default)]
pub struct Track {
    /// It has the value from then on.
    pub values: Vec<(f64, i64)>,
    pub texts: Vec<(f64, Vec<u8>)>,
}

/// A record on the clock of the replay: seconds since it began, over all restarts.
#[derive(Clone, Debug)]
pub struct Course {
    pub tracks: Vec<Track>,
    /// When the program started, the first time included.
    pub starts: Vec<(f64, i64)>,
    pub end: f64,
}

impl Course {
    /// From the boot `first` on; its moment `zero` becomes 0.
    pub fn new(r: &Record, first: usize, zero: f64) -> Course {
        let mut c = Course { tracks: vec![Track::default(); r.channels.len()], starts: Vec::new(), end: 0.0 };
        let mut origin = -zero;
        for b in &r.boots[first..] {
            c.starts.push((origin, b.cause));
            for (channel, value) in &b.before {
                c.tracks[*channel].values.push((origin + b.from.unwrap_or(0.0), *value));
            }
            for x in &b.changes {
                let at = origin + x.at;
                match &x.what {
                    What::Value(v) => c.tracks[x.channel].values.push((at, *v)),
                    What::Text(t) => c.tracks[x.channel].texts.push((at, t.clone())),
                }
            }
            c.end = origin + b.end;
            origin = c.end + TICK;
        }
        // Of a count only how far it has gone since then.
        for (track, _) in c.tracks.iter_mut().zip(&r.channels).filter(|(_, x)| x.kind == Kind::Count) {
            let first = track.values.first().map_or(0, |v| v.1);
            track.values.iter_mut().for_each(|v| v.1 -= first);
        }
        c
    }
}

impl Track {
    /// Lowest and highest value between two moments, if any was known.
    fn within(&self, from: f64, to: f64) -> Option<(i64, i64)> {
        let first = self.values.partition_point(|(at, _)| *at <= from).saturating_sub(1);
        let some = self.values[first..].iter().take_while(|(at, _)| *at <= to).map(|(_, v)| *v);
        some.fold(None, |m: Option<(i64, i64)>, v| Some(m.map_or((v, v), |(a, b)| (a.min(v), b.max(v)))))
    }

    fn has(&self, value: i64, from: f64, to: f64) -> bool {
        let first = self.values.partition_point(|(at, _)| *at <= from).saturating_sub(1);
        self.values[first..].iter().take_while(|(at, _)| *at <= to).any(|(_, v)| *v == value)
    }

    pub fn at(&self, at: f64) -> Option<i64> {
        self.values[..self.values.partition_point(|(t, _)| *t <= at)].last().map(|(_, v)| *v)
    }
}

/// Where two courses part.
#[derive(Clone, Debug, PartialEq)]
pub struct Parting {
    pub at: f64,
    pub what: Apart,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Apart {
    /// The device has one value, the simulation others.
    Value { channel: usize, device: Option<i64>, simulated: Option<i64> },
    /// Only one of them says it, or they say different things.
    Text { channel: usize, device: Option<Vec<u8>>, simulated: Option<Vec<u8>> },
    /// The device started again, for this reason, and the simulation did not.
    Restart { cause: i64 },
    /// The simulation did, and the device did not.
    SimulatedRestart { cause: i64 },
}

pub struct Rules<'a> {
    pub record: &'a Record,
    /// Moments are taken as the same when they are no further apart, seconds.
    pub slack: f64,
}

impl Rules<'_> {
    /// Channels that the replay does not dictate.
    fn compared(&self, kinds: &'static [Kind]) -> impl Iterator<Item = usize> {
        let all = self.record.channels.iter().enumerate();
        all.filter(|(_, c)| kinds.contains(&c.kind)).map(|(i, _)| i).collect::<Vec<_>>().into_iter()
    }

    /// The values that are taken for the same as `value` of a channel. Both records leave out
    /// changes of one step.
    fn reach(&self, channel: usize) -> i64 {
        2 * self.record.channels[channel].step.max(1.0) as i64
    }

    /// The first moment at which the device does what the simulated one does not.
    pub fn part(&self, device: &Course, simulated: &Course, end: f64) -> Option<Parting> {
        let channels = self.each(device, simulated, end).into_iter().filter_map(|(_, p)| p);
        channels.chain(self.restart(device, simulated, end)).min_by(|a, b| a.at.total_cmp(&b.at))
    }

    /// The same for each channel by itself. An input differs only if one of the two has never noted it.
    pub fn each(&self, device: &Course, simulated: &Course, end: f64) -> Vec<(usize, Option<Parting>)> {
        let one = |channel: usize| {
            let never = self.never(channel, device, simulated, end);
            match self.record.channels[channel].kind {
                Kind::Event => self.text(channel, device, simulated, end),
                Kind::Input => never,
                _ => never.or_else(|| self.value(channel, device, simulated, end)),
            }
        };
        let all = self.compared(&[Kind::Measured, Kind::State, Kind::Count, Kind::Event, Kind::Input]);
        all.map(|c| (c, one(c))).collect()
    }

    fn value(&self, channel: usize, device: &Course, simulated: &Course, end: f64) -> Option<Parting> {
        let (a, b, s) = (&device.tracks[channel], &simulated.tracks[channel], self.slack);
        let exact = self.record.channels[channel].kind.is_exact();
        // Before that, somebody has not looked yet.
        let begin = a.values.first()?.0.max(b.values.first().map_or(0.0, |v| v.0));
        let changes = a.values.iter().chain(&b.values).map(|(at, _)| *at);
        let mut looks: Vec<f64> = changes.flat_map(|at| [at, at + s]).filter(|at| *at >= begin && *at <= end - s).collect();
        looks.sort_by(f64::total_cmp);
        for at in looks {
            let is = a.at(at)?;
            let reach = self.reach(channel);
            let near = |(low, high): (i64, i64)| is >= low.saturating_sub(reach) && is <= high.saturating_add(reach);
            let same = if exact { b.has(is, at - s, at + s) } else { b.within(at - s, at + s).is_some_and(near) };
            if !same {
                return Some(Parting { at, what: Apart::Value { channel, device: Some(is), simulated: b.at(at) } });
            }
        }
        None
    }

    /// One of them has noted something, and the other nothing at all: a sensor that does not answer.
    fn never(&self, channel: usize, device: &Course, simulated: &Course, end: f64) -> Option<Parting> {
        let first = |c: &Course| c.tracks[channel].values.first().copied();
        let (at, device, simulated) = match (first(device), first(simulated)) {
            (Some((at, v)), None) => (at, Some(v), None),
            (None, Some((at, v))) => (at, None, Some(v)),
            _ => return None,
        };
        (at <= end - self.slack).then_some(Parting { at, what: Apart::Value { channel, device, simulated } })
    }

    fn text(&self, channel: usize, device: &Course, simulated: &Course, end: f64) -> Option<Parting> {
        let (a, b) = (&device.tracks[channel].texts, &simulated.tracks[channel].texts);
        (0..a.len().max(b.len())).find_map(|i| {
            let (x, y) = (a.get(i), b.get(i));
            let same = matches!((x, y), (Some(x), Some(y)) if x.1 == y.1 && (x.0 - y.0).abs() <= self.slack);
            let at = x.map_or(f64::INFINITY, |x| x.0).min(y.map_or(f64::INFINITY, |y| y.0));
            let text = |t: Option<&(f64, Vec<u8>)>| t.map(|t| t.1.clone());
            (!same && at <= end - self.slack).then(|| Parting { at, what: Apart::Text { channel, device: text(x), simulated: text(y) } })
        })
    }

    fn restart(&self, device: &Course, simulated: &Course, end: f64) -> Option<Parting> {
        let again = |c: &Course| c.starts.get(1).copied().filter(|(at, _)| *at <= end);
        match (again(device), again(simulated)) {
            (Some((at, cause)), None) => Some(Parting { at, what: Apart::Restart { cause } }),
            (None, Some((at, cause))) => Some(Parting { at, what: Apart::SimulatedRestart { cause } }),
            _ => None,
        }
    }

    /// The moments of the looks.
    fn looks(end: f64) -> impl Iterator<Item = f64> {
        (0..LOOKS).map(move |i| end * (i as f64 + 0.5) / LOOKS as f64)
    }

    /// What is left between two courses at each look at each channel, in units of what the record
    /// can tell apart; positive where the device has more.
    pub fn left(&self, device: &Course, simulated: &Course, end: f64) -> Vec<f64> {
        let s = self.slack;
        let mut out = Vec::new();
        for channel in self.compared(&[Kind::Measured, Kind::State, Kind::Count]) {
            let (a, b) = (&device.tracks[channel], &simulated.tracks[channel]);
            let exact = self.record.channels[channel].kind.is_exact();
            out.extend(Rules::looks(end).map(|at| {
                let Some(is) = a.at(at) else { return 0.0 };
                match b.within(at - s, at + s) {
                    None => MOST,
                    Some(_) if exact => f64::from(!b.has(is, at - s, at + s)) * MOST,
                    Some((low, high)) => ((is - is.clamp(low, high)) as f64 / self.reach(channel) as f64).clamp(-MOST, MOST),
                }
            }));
        }
        out
    }

    /// The values themselves at the same looks and in the same units.
    pub fn values(&self, c: &Course, end: f64) -> Vec<f64> {
        let mut out = Vec::new();
        for channel in self.compared(&[Kind::Measured, Kind::State, Kind::Count]) {
            let exact = self.record.channels[channel].kind.is_exact();
            let one = |at| c.tracks[channel].at(at).map_or(0.0, |v| v as f64 / self.reach(channel) as f64);
            out.extend(Rules::looks(end).map(|at| if exact { 0.0 } else { one(at) }));
        }
        out
    }

    /// What texts, restarts and channels that only one of them has noted add to the mean square of what is left.
    pub fn otherwise(&self, device: &Course, simulated: &Course, end: f64) -> f64 {
        let apart = self.text_channels_differ(device, simulated, end) || self.restart(device, simulated, end).is_some();
        let mut all = self.compared(&[Kind::Measured, Kind::State, Kind::Count, Kind::Input]);
        let never = all.any(|c| self.never(c, device, simulated, end).is_some());
        (f64::from(apart) + f64::from(never)) * MOST
    }

    fn text_channels_differ(&self, device: &Course, simulated: &Course, end: f64) -> bool {
        self.compared(&[Kind::Event]).any(|c| self.text(c, device, simulated, end).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::super::record::Channel;
    use super::*;

    fn record() -> Record {
        let channel = |name: &str, kind, step| Channel { name: name.into(), kind, per_unit: 1.0, step, unit: String::new() };
        Record {
            device: "x".into(),
            ask: "box".into(),
            channels: vec![channel("volts", Kind::Measured, 5.0), channel("mode", Kind::State, 0.0), channel("said", Kind::Event, 0.0)],
            boots: Vec::new(),
            stopped: false,
        }
    }

    fn course(volts: &[(f64, i64)], mode: &[(f64, i64)], said: &[(f64, &str)]) -> Course {
        let of = |v: &[(f64, i64)]| Track { values: v.to_vec(), texts: Vec::new() };
        let texts = said.iter().map(|(at, t)| (*at, t.as_bytes().to_vec())).collect();
        Course { tracks: vec![of(volts), of(mode), Track { values: Vec::new(), texts }], starts: vec![(0.0, 0)], end: 10.0 }
    }

    #[test]
    fn the_first_moment_counts() {
        let r = record();
        let rules = Rules { record: &r, slack: 0.02 };
        let sound = course(&[(0.0, 100), (4.0, 50)], &[(0.0, 0), (5.0, 1)], &[(6.0, "on")]);
        assert_eq!(rules.part(&sound, &sound, 10.0), None);
        assert!(rules.left(&sound, &sound, 10.0).iter().all(|x| *x == 0.0));
        // A little later, and within twice the step.
        let near = course(&[(0.0, 109), (4.01, 45)], &[(0.0, 0), (5.015, 1)], &[(6.01, "on")]);
        assert_eq!(rules.part(&near, &sound, 10.0), None);
        let low = course(&[(0.0, 100), (4.0, 30)], &[(0.0, 0), (5.0, 2)], &[(6.0, "off")]);
        let part = rules.part(&low, &sound, 10.0).unwrap();
        assert_eq!(part.at, 4.0);
        assert_eq!(part.what, Apart::Value { channel: 0, device: Some(30), simulated: Some(50) });
        let most = |c: &Course| rules.left(c, &sound, 10.0).into_iter().map(f64::abs).fold(0.0, f64::max);
        assert_eq!((most(&near), most(&low)), (0.9, MOST));
    }

    #[test]
    fn silence_is_a_difference() {
        let r = record();
        let rules = Rules { record: &r, slack: 0.02 };
        let (both, one) = (course(&[(0.0, 1)], &[(3.0, 7)], &[]), course(&[(0.0, 1)], &[], &[]));
        let parting = |device, simulated| Parting { at: 3.0, what: Apart::Value { channel: 1, device, simulated } };
        assert_eq!(rules.part(&one, &both, 10.0), Some(parting(None, Some(7))));
        assert_eq!(rules.part(&both, &one, 10.0), Some(parting(Some(7), None)));
        let each = rules.each(&one, &both, 10.0);
        assert_eq!(each.iter().map(|(_, p)| p.is_some()).collect::<Vec<_>>(), [false, true, false]);
        // It may have come after the end.
        assert_eq!(rules.part(&one, &both, 3.0), None);
        assert!(rules.otherwise(&one, &both, 10.0) > 0.0);
    }

    #[test]
    fn a_count_begins_anywhere() {
        let said = |values: &[i64]| {
            let change = |v: &i64| super::super::record::Change { at: 0.1, channel: 0, what: What::Value(*v) };
            let boot = |v| super::super::record::Boot { changes: vec![change(v)], end: 1.0, ..Default::default() };
            let channels = vec![Channel { kind: Kind::Count, ..record().channels[1].clone() }];
            Record { channels, boots: values.iter().map(boot).collect(), ..record() }
        };
        let (device, simulated, slow) = (said(&[7, 8]), said(&[1, 2]), said(&[1, 1]));
        let rules = Rules { record: &device, slack: 0.02 };
        let part = |r: &Record| rules.part(&Course::new(&device, 0, 0.0), &Course::new(r, 0, 0.0), 2.0);
        assert_eq!(part(&simulated), None);
        assert_eq!(part(&slow).unwrap().what, Apart::Value { channel: 0, device: Some(1), simulated: Some(0) });
    }

    #[test]
    fn texts_and_restarts() {
        let r = record();
        let rules = Rules { record: &r, slack: 0.02 };
        let one = |said: &[(f64, &str)]| course(&[(0.0, 1)], &[(0.0, 0)], said);
        let part = rules.part(&one(&[(1.0, "a"), (3.0, "c")]), &one(&[(1.0, "a"), (2.0, "b"), (3.0, "c")]), 10.0).unwrap();
        assert_eq!(part.at, 2.0);
        assert_eq!(part.what, Apart::Text { channel: 2, device: Some(b"c".into()), simulated: Some(b"b".into()) });
        let mut again = one(&[]);
        again.starts.push((7.0, 2));
        assert_eq!(rules.part(&again, &one(&[]), 10.0).unwrap(), Parting { at: 7.0, what: Apart::Restart { cause: 2 } });
        assert!(matches!(rules.part(&one(&[]), &again, 10.0).unwrap().what, Apart::SimulatedRestart { cause: 2 }));
    }
}
