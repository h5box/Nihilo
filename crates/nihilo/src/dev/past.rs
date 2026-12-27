//! What has been done to a device, so that the next one gets the same.

use crate::step::{Push, Request, Server};
use nihilo_ir::Diag;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Deeds that are kept with their time. Whoever moves a slider makes some 60 a second.
const MANY: usize = 200_000;

/// How the world stands: what was said last about each stimulus and body.
#[derive(Clone, Default, Serialize)]
pub struct World {
    set: BTreeMap<String, f64>,
    load: BTreeMap<String, f64>,
    block: BTreeMap<String, bool>,
    push: BTreeMap<String, Push>,
}

impl World {
    pub fn add(&mut self, r: &Request) {
        match r {
            Request::Step { set, .. } => self.set.extend(set.clone()),
            Request::Touch { load, block, push, .. } => {
                self.load.extend(load.clone());
                self.block.extend(block.clone());
                self.push.extend(push.clone());
            }
            _ => {}
        }
    }

    pub fn turn(&mut self, name: &str, value: f64) {
        self.set.insert(name.into(), value);
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty() && self.load.is_empty() && self.block.is_empty() && self.push.is_empty()
    }
}

#[derive(Default)]
pub struct Past {
    deeds: Vec<(f64, Request)>,
    /// There were too many, and only [`World`] is left of the first.
    cut: bool,
    pub world: World,
    /// The scenario with which it began.
    pub plays: Option<String>,
    /// With the number of a snapshot: what had been done until then.
    kept: Vec<(usize, World)>,
}

impl Past {
    /// Nothing has been done yet but to begin with this scenario.
    pub fn of(plays: Option<String>) -> Past {
        Past { plays, ..Past::default() }
    }

    /// Remembers what lasts of a request that has been done at that time.
    pub fn add(&mut self, at: f64, r: &Request) {
        let mut deed = r.clone();
        match &mut deed {
            Request::Step { seconds, send, set, volts } => {
                if send.is_empty() && set.is_empty() {
                    return;
                }
                *seconds = 0.0;
                volts.clear();
            }
            Request::Touch { .. } => {}
            _ => return,
        }
        self.world.add(&deed);
        if self.deeds.len() == MANY {
            self.deeds.clear();
            self.cut = true;
        }
        self.deeds.push((at, deed));
    }

    pub fn keep(&mut self) {
        self.kept.push((self.deeds.len(), self.world.clone()));
    }

    pub fn back(&mut self, to: usize) {
        if let Some((count, world)) = self.kept.get(to) {
            self.deeds.truncate(*count);
            self.world = world.clone();
        }
    }

    /// Snapshots go with the device they are of.
    pub fn forget_kept(&mut self) {
        self.kept.clear();
    }

    /// Whether somebody has turned it at that time or later.
    pub fn has_turned(&self, name: &str, at: f64) -> bool {
        let turns = |r: &Request| matches!(r, Request::Step { set, .. } if set.contains_key(name));
        self.deeds.iter().rev().take_while(|(t, _)| *t >= at).any(|(_, r)| turns(r))
    }

    pub fn is_cut(&self) -> bool {
        self.cut
    }

    pub fn deed(&self, i: usize) -> Option<&Request> {
        self.deeds.get(i).map(|(_, deed)| deed)
    }

    /// When each was done.
    pub fn times(&self) -> impl Iterator<Item = f64> {
        self.deeds.iter().map(|(at, _)| *at)
    }

    pub fn world(&self) -> [Request; 2] {
        let World { set, load, block, push } = self.world.clone();
        let send = BTreeMap::new();
        [Request::Step { seconds: 0.0, send, set, volts: Vec::new() }, Request::Touch { place: BTreeMap::new(), load, block, push }]
    }
}

/// Pauses that are shortened are not shorter than this, or it would not be the same that is done: a button bounces for some
/// milliseconds, and a firmware looks at it some hundred times a second.
const PAUSE: f64 = 0.1;

/// The same as [`within`], but nothing that comes before `whole` is moved: a scenario goes on at its own pace, and what somebody
/// does meanwhile has its place in it.
pub fn within_after(whole: f64, now: f64, due: &[f64], seconds: f64) -> Option<Vec<f64>> {
    let kept = due.partition_point(|t| *t <= whole);
    let from = if kept == due.len() { due.last().map_or(now, |t| t.max(now)) } else { whole.max(now) };
    let left = seconds - (from - now);
    if left < 0.0 {
        return None;
    }
    let after = within(from, &due[kept..], left)?;
    Some(due[..kept].iter().copied().chain(after).collect())
}

/// Times for what is still to come, all within so many seconds from `now`: only the longest pauses become shorter. Nothing,
/// if that is not enough.
pub fn within(now: f64, due: &[f64], seconds: f64) -> Option<Vec<f64>> {
    let gaps: Vec<f64> = due.iter().scan(now, |last, t| Some(t - std::mem::replace(last, *t))).collect();
    let all = |most: f64| gaps.iter().map(|g| g.min(most)).sum::<f64>();
    if all(PAUSE) > seconds {
        return None;
    }
    let (mut low, mut high) = (PAUSE, gaps.iter().copied().fold(PAUSE, f64::max));
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        *(if all(middle) > seconds { &mut high } else { &mut low }) = middle;
    }
    Some(
        gaps.iter()
            .scan(now, |t, g| {
                *t += g.min(low);
                Some(*t)
            })
            .collect(),
    )
}

/// Does it once more, to another device, and tells what that has no place for. Each name by itself, for whatever cannot be
/// done changes nothing.
pub fn redo(s: &mut Server, r: &Request, left_out: &mut BTreeSet<String>) -> Result<(), Diag> {
    match r {
        Request::Step { send, set, .. } => {
            let sets = set.iter().map(|(name, x)| (name, s.ready(0.0, &BTreeMap::new(), &only(name, x), &[])));
            let sends = send.iter().map(|(name, x)| (name, s.ready(0.0, &only(name, x), &BTreeMap::new(), &[])));
            for (name, ready) in sets.chain(sends).collect::<Vec<_>>() {
                match ready {
                    Ok(ready) => s.does(&ready)?,
                    Err(_) => drop(left_out.insert(name.clone())),
                }
            }
        }
        Request::Touch { place, load, block, push } => {
            let nothing = || (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
            let mut all = Vec::new();
            all.extend(place.iter().map(|(name, x)| (name, (only(name, x), nothing().1, nothing().2, nothing().3))));
            all.extend(load.iter().map(|(name, x)| (name, (nothing().0, only(name, x), nothing().2, nothing().3))));
            all.extend(block.iter().map(|(name, x)| (name, (nothing().0, nothing().1, only(name, x), nothing().3))));
            all.extend(push.iter().map(|(name, x)| (name, (nothing().0, nothing().1, nothing().2, only(name, x)))));
            for (name, (place, load, block, push)) in all {
                if s.answer(Request::Touch { place, load, block, push }).is_err() {
                    left_out.insert(name.clone());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn only<T: Clone>(name: &str, x: &T) -> BTreeMap<String, T> {
    BTreeMap::from([(name.into(), x.clone())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_become_shorter() {
        let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        // Pressed for 0.2 s after 10 s, once more after a minute, and then nothing for half an hour
        let due = [10.0, 10.2, 70.0, 70.2, 1870.0];
        let all = within(0.0, &due, 30.4).unwrap();
        assert!(near(&all, &[10.0, 10.2, 20.2, 20.4, 30.4]), "{all:?}");
        assert!(near(&within(0.0, &due, 9000.0).unwrap(), &due), "there is time enough");
        assert!(near(&within(65.0, &due[2..], 5.4).unwrap(), &[67.6, 67.8, 70.4]));
        // A brain that says something every 20 ms
        let many: Vec<f64> = (1..=1000).map(|i| f64::from(i) * 0.02).collect();
        assert_eq!(within(0.0, &many, 10.0), None);
        assert!(near(&within(0.0, &many, 21.0).unwrap(), &many));
        // A scenario of 12 s keeps what was done in it, and there is no time for one of 40 s.
        let all = within_after(12.0, 0.0, &due, 32.2).unwrap();
        assert!(near(&all, &[10.0, 10.2, 22.0, 22.2, 32.2]), "{all:?}");
        assert_eq!(within_after(40.0, 0.0, &due, 32.4), None);
        assert!(near(&within_after(12.0, 0.0, &[3.0, 9.0], 9.5).unwrap(), &[3.0, 9.0]), "it is not even over");
    }

    #[test]
    fn a_world_as_it_was_left() {
        let set = |name: &str, x: f64| Request::Step { seconds: 1.0, send: BTreeMap::new(), set: only(name, &x), volts: vec!["V".into()] };
        let mut p = Past::default();
        p.add(0.0, &set("sw.pressed", 1.0));
        p.keep();
        p.add(1.0, &set("sw.pressed", 0.0));
        p.add(2.0, &set("env.temperature", 30.0));
        p.add(3.0, &Request::Step { seconds: 1.0, send: BTreeMap::new(), set: BTreeMap::new(), volts: Vec::new() });
        assert_eq!(p.times().collect::<Vec<_>>(), [0.0, 1.0, 2.0], "to look at it is no deed");
        let world = |p: &Past| match &p.world()[0] {
            Request::Step { set, .. } => set.clone().into_iter().collect::<Vec<_>>(),
            _ => panic!(),
        };
        assert_eq!(world(&p), [("env.temperature".into(), 30.0), ("sw.pressed".into(), 0.0)]);
        p.back(0);
        assert_eq!((p.times().collect::<Vec<_>>(), world(&p)), (vec![0.0], vec![("sw.pressed".into(), 1.0)]));
        for i in 0..MANY {
            p.add(i as f64, &set("knob.angle", i as f64));
        }
        assert!(p.is_cut() && p.times().count() < MANY && world(&p).len() == 2);
    }
}
