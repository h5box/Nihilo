//! Pin assignment: gives every `mcu.pwm(buzz)` in the source real pins, so that
//! no two functions fight over a pin, a peripheral channel or a remap field.
//!
//! Functions with a peripheral are searched depth first. Plain inputs and
//! outputs take what is left; a branch ends as soon as they no longer fit. Of
//! several equal requests only one order is tried.

use nihilo_ir::{FunctionDef, FunctionMap, Interface, PartDef};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Request {
    pub interface: Interface,
    pub label: String,
    /// Pins the source insists on: role -> pin index.
    pub fixed: BTreeMap<String, usize>,
    /// Pins recorded in the lock file.
    pub locked: Option<Vec<usize>>,
    /// Pins that would not survive what other parts put on the wire.
    pub unfit: Vec<usize>,
}

/// Index into the `maps` of the request's function definition.
pub type Choice = usize;

#[derive(Debug, Default, PartialEq)]
pub struct Assignment {
    pub choices: Vec<Choice>,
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

/// Whether a map of `f` has the pins the source insists on.
pub fn obeys(f: &FunctionDef, m: &FunctionMap, fixed: &BTreeMap<String, usize>) -> bool {
    fixed.iter().all(|(role, pin)| f.roles.iter().position(|x| x == role).is_some_and(|k| m.pins[k] == *pin))
}

/// Two functions may coexist when they use different pins, do not need the
/// same peripheral channel, and agree on every remap field both depend on.
pub fn compatible(a: &FunctionMap, b: &FunctionMap) -> bool {
    if a.pins.iter().any(|p| b.pins.contains(p)) {
        return false;
    }
    let same = !a.peripheral.is_empty() && a.peripheral == b.peripheral;
    if same && (a.channel.is_none() || b.channel.is_none() || a.channel == b.channel) {
        return false;
    }
    a.remap.iter().all(|(k, v)| b.remap.get(k).is_none_or(|w| w == v))
}

/// Picks one map per request. `taken` are pins wired up directly in source.
pub fn assign(def: &PartDef, requests: &[Request], taken: &[usize]) -> Result<Assignment, Failure> {
    let mut options: Vec<Vec<Choice>> = Vec::new();
    for (i, r) in requests.iter().enumerate() {
        let f = function(def, r.interface).ok_or(Failure::NoFunction { request: i })?;
        let ok = |m: &FunctionMap| obeys(f, m, &r.fixed) && !m.pins.iter().any(|p| taken.contains(p));
        let all: Vec<Choice> = (0..f.maps.len()).filter(|&k| ok(&f.maps[k])).collect();
        if all.is_empty() {
            return Err(Failure::BadPins { request: i });
        }
        // A pin that needs a level shifter is better than none.
        let fit: Vec<Choice> = all.iter().copied().filter(|&k| !f.maps[k].pins.iter().any(|p| r.unfit.contains(p))).collect();
        options.push(if fit.is_empty() { all } else { fit });
    }
    let search = Search { def, requests };

    // Outputs of one timer have one frequency, so as few as possible share one.
    let pwm: Vec<usize> = (0..requests.len()).filter(|&i| requests[i].interface == Interface::Pwm).collect();
    let mut timers: BTreeSet<&str> = BTreeSet::new();
    for &i in &pwm {
        timers.extend(options[i].iter().map(|&c| search.map(i, c).peripheral.as_str()));
    }
    let pairs = |n: usize| n * n.saturating_sub(1) / 2;
    let least_shared = timers.len().checked_sub(1).map_or(0, |last| {
        let (each, more) = (pwm.len() / (last + 1), pwm.len() % (last + 1));
        more * pairs(each + 1) + (last + 1 - more) * pairs(each)
    });

    // The board that exists counts more than any wish.
    let locked: Vec<usize> = (0..requests.len()).filter(|&i| !search.keep(i, &options[i]).is_empty()).collect();
    let attempt = |released: &[usize]| {
        let kept: Vec<Vec<Choice>> = (0..requests.len())
            .map(|i| if locked.contains(&i) && !released.contains(&i) { search.keep(i, &options[i]) } else { options[i].clone() })
            .collect();
        search.run(&kept, usize::MAX).and_then(|_| (least_shared..).find_map(|n| search.run(&kept, n)))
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
    let Some(choices) = found else { return Err(search.reason(&options, taken)) };

    let map = |i: usize| search.map(i, choices[i]);
    let mut shared = Vec::new();
    for (k, &a) in pwm.iter().enumerate() {
        shared.extend(pwm[k + 1..].iter().filter(|&&b| map(a).peripheral == map(b).peripheral).map(|&b| (a, b)));
    }
    // Also those whose old pins the source has given away.
    let moved = (0..requests.len()).filter(|&i| requests[i].locked.as_ref().is_some_and(|old| *old != map(i).pins)).collect();
    Ok(Assignment { moved, shared, choices })
}

struct Search<'a> {
    def: &'a PartDef,
    requests: &'a [Request],
}

impl<'a> Search<'a> {
    fn map(&self, request: usize, c: Choice) -> &'a FunctionMap {
        &function(self.def, self.requests[request].interface).unwrap().maps[c]
    }

    /// The options that leave the request where the lock file has it.
    fn keep(&self, i: usize, options: &[Choice]) -> Vec<Choice> {
        let Some(pins) = &self.requests[i].locked else { return Vec::new() };
        options.iter().copied().filter(|&c| self.map(i, c).pins == *pins).collect()
    }

    /// At most `sharing` pairs of PWM outputs may use one timer. Requests with no
    /// options are left out.
    fn run(&self, options: &[Vec<Choice>], sharing: usize) -> Option<Vec<Choice>> {
        let there = (0..options.len()).filter(|&i| !options[i].is_empty());
        let (plain, mut hard): (Vec<usize>, Vec<usize>) =
            there.partition(|&i| options[i].iter().all(|&c| self.map(i, c).peripheral.is_empty() && self.map(i, c).pins.len() == 1));
        // Most constrained first, equal ones side by side.
        hard.sort_by_key(|&i| (options[i].len(), self.requests[i].interface.name(), i));
        let mut chosen = vec![0; options.len()];
        let mut used = Vec::new();
        self.go(&hard, &plain, options, sharing, 0, &mut used, &mut chosen).then_some(chosen)
    }

    #[allow(clippy::too_many_arguments)]
    fn go(
        &self,
        hard: &[usize],
        plain: &[usize],
        options: &[Vec<Choice>],
        sharing: usize,
        depth: usize,
        used: &mut Vec<&'a FunctionMap>,
        chosen: &mut [Choice],
    ) -> bool {
        let Some(rest) = self.hand_out(plain, options, used) else { return false };
        let Some(&i) = hard.get(depth) else {
            for (&i, c) in plain.iter().zip(rest) {
                chosen[i] = c;
            }
            return true;
        };
        let twin = depth
            .checked_sub(1)
            .map(|k| hard[k])
            .filter(|&j| self.requests[j].interface == self.requests[i].interface && options[j] == options[i]);
        let pwm = self.requests[i].interface == Interface::Pwm;
        for &c in &options[i] {
            // Swapping two equal requests gives nothing new.
            if twin.is_some_and(|j| c <= chosen[j]) {
                continue;
            }
            let m = self.map(i, c);
            if used.iter().any(|u| !compatible(m, u)) {
                continue;
            }
            let on_timer = |(k, u): &(usize, &&FunctionMap)| {
                pwm && self.requests[hard[*k]].interface == Interface::Pwm && u.peripheral == m.peripheral
            };
            let Some(sharing) = sharing.checked_sub(used.iter().enumerate().filter(on_timer).count()) else { continue };
            used.push(m);
            chosen[i] = c;
            if self.go(hard, plain, options, sharing, depth + 1, used, chosen) {
                return true;
            }
            used.pop();
        }
        false
    }

    /// Plain pins for the plain requests, by growing a matching.
    fn hand_out(&self, plain: &[usize], options: &[Vec<Choice>], used: &[&FunctionMap]) -> Option<Vec<Choice>> {
        let mut owner: BTreeMap<usize, usize> = BTreeMap::new();
        let mut got = vec![0; plain.len()];
        fn seek(
            k: usize,
            pins: &dyn Fn(usize) -> Vec<(Choice, usize)>,
            owner: &mut BTreeMap<usize, usize>,
            got: &mut [Choice],
            seen: &mut Vec<usize>,
        ) -> bool {
            for (c, pin) in pins(k) {
                if seen.contains(&pin) {
                    continue;
                }
                seen.push(pin);
                let free = match owner.get(&pin).copied() {
                    None => true,
                    Some(other) => seek(other, pins, owner, got, seen),
                };
                if free {
                    owner.insert(pin, k);
                    got[k] = c;
                    return true;
                }
            }
            false
        }
        let pins = |k: usize| -> Vec<(Choice, usize)> {
            let i = plain[k];
            let pin = |&c: &Choice| (c, self.map(i, c).pins[0]);
            options[i].iter().map(pin).filter(|(_, p)| !used.iter().any(|u| u.pins.contains(p))).collect()
        };
        (0..plain.len()).all(|k| seek(k, &pins, &mut owner, &mut got, &mut Vec::new())).then_some(got)
    }

    fn reason(&self, options: &[Vec<Choice>], taken: &[usize]) -> Failure {
        let needed = self.requests.iter().map(|r| function(self.def, r.interface).unwrap().roles.len()).sum();
        let of_use = |pin: &usize| {
            let asked = |f: &&FunctionDef| self.requests.iter().any(|r| r.interface == f.interface);
            !taken.contains(pin) && self.def.functions.iter().filter(asked).any(|f| f.maps.iter().any(|m| m.pins.contains(pin)))
        };
        let free = (0..self.def.pins.len()).filter(of_use).count();
        if needed > free {
            return Failure::TooMany { needed, free };
        }
        // Leave out one after the other as long as the rest still fails.
        let mut group = options.to_vec();
        for i in (0..group.len()).rev() {
            let saved = std::mem::take(&mut group[i]);
            if self.run(&group, usize::MAX).is_some() {
                group[i] = saved;
            }
        }
        Failure::Conflict { requests: (0..group.len()).filter(|&i| !group[i].is_empty()).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::*;

    fn map(pins: &[usize], peripheral: &str, channel: Option<u32>, remap: Option<(&str, u32)>) -> FunctionMap {
        FunctionMap {
            pins: pins.to_vec(),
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
                    roles: vec!["sda".into(), "scl".into()],
                    maps: vec![map(&[0, 1], "I2C1", None, Some(("I2C1", 0))), map(&[2, 3], "I2C1", None, Some(("I2C1", 1)))],
                },
                FunctionDef {
                    interface: Interface::Pwm,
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
            off_board: false,
            mass_g: None,
            span: None,
        }
    }

    fn req(interface: Interface, label: &str) -> Request {
        Request { interface, label: label.into(), fixed: BTreeMap::new(), locked: None, unfit: vec![] }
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
        r.locked = Some(vec![5]);
        assert_eq!(assign(&def, std::slice::from_ref(&r), &[]).unwrap(), Assignment { choices: vec![5], ..Default::default() });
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
        led.locked = Some(vec![0]);
        let mut lamp = req(Interface::Output, "lamp");
        lamp.locked = Some(vec![2]);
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

    /// Any answer is checked against trying everything.
    #[test]
    fn agrees_with_exhaustive_search() {
        let mut seed = 7u64;
        let mut below = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for round in 0..3000 {
            let mut def = chip();
            for f in &mut def.functions {
                f.maps.truncate(1 + below(f.maps.len() as u64) as usize);
            }
            let kinds = [Interface::I2c, Interface::Pwm, Interface::Pwm, Interface::Output, Interface::Output];
            let mut rs: Vec<Request> = (0..1 + below(5)).map(|i| req(kinds[below(5) as usize], &i.to_string())).collect();
            for r in &mut rs {
                if below(4) == 0 {
                    let f = function(&def, r.interface).unwrap();
                    r.locked = Some(f.maps[below(f.maps.len() as u64) as usize].pins.clone());
                }
            }
            let maps: Vec<&[FunctionMap]> = rs.iter().map(|r| function(&def, r.interface).unwrap().maps.as_slice()).collect();
            let mut best: Option<(usize, usize)> = None;
            let total: usize = maps.iter().map(|m| m.len()).product();
            for mut n in 0..total {
                let pick: Vec<&FunctionMap> = maps
                    .iter()
                    .map(|m| {
                        let k = n % m.len();
                        n /= m.len();
                        &m[k]
                    })
                    .collect();
                if (0..pick.len()).all(|i| (0..i).all(|j| compatible(pick[i], pick[j]))) {
                    let moved = pick.iter().zip(&rs).filter(|(m, r)| r.locked.as_ref().is_some_and(|l| *l != m.pins)).count();
                    let shares = |i: usize, j: usize| {
                        rs[i].interface == Interface::Pwm && rs[j].interface == Interface::Pwm && pick[i].peripheral == pick[j].peripheral
                    };
                    let shared = (0..pick.len()).map(|i| (0..i).filter(|&j| shares(i, j)).count()).sum();
                    best = Some(best.map_or((moved, shared), |b| b.min((moved, shared))));
                }
            }
            match (assign(&def, &rs, &[]), best) {
                (Ok(a), Some((least, shared))) => {
                    let pick: Vec<&FunctionMap> = a.choices.iter().zip(&maps).map(|(&c, m)| &m[c]).collect();
                    assert!((0..pick.len()).all(|i| (0..i).all(|j| compatible(pick[i], pick[j]))), "round {round}");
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
