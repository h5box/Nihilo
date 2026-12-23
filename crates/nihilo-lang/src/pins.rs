//! Pin assignment: gives every `mcu.pwm(buzz)` in the source real pins, so that
//! no two functions fight over a pin, a peripheral channel or a remap field.

use nihilo_ir::{FunctionMap, Interface, PartDef};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Request {
    pub interface: Interface,
    pub label: String,
    /// Pins the source insists on: role -> pin index.
    pub fixed: BTreeMap<String, usize>,
    /// Pins recorded in the lock file, tried first.
    pub preferred: Option<Vec<usize>>,
}

/// Index into the `maps` of the request's function definition.
pub type Choice = usize;

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The chip has no such function at all.
    NoFunction { request: usize },
    /// No map satisfies the fixed pins.
    BadPins { request: usize },
    /// Each function fits alone, together they do not. Lists the requests that
    /// cannot be satisfied at the same time.
    Conflict { requests: Vec<usize> },
}

fn maps(def: &PartDef, interface: Interface) -> Option<&nihilo_ir::FunctionDef> {
    def.functions.iter().find(|f| f.interface == interface)
}

/// Two functions may coexist when they use different pins, do not need the
/// same peripheral channel, and agree on every remap field both depend on.
pub fn compatible(a: &FunctionMap, b: &FunctionMap) -> bool {
    if a.pins.iter().any(|p| b.pins.contains(p)) {
        return false;
    }
    if !a.peripheral.is_empty() && a.peripheral == b.peripheral && (a.channel.is_none() || a.channel == b.channel) {
        return false;
    }
    a.remap.iter().all(|(k, v)| b.remap.get(k).is_none_or(|w| w == v))
}

/// Picks one map per request. `taken` are pins wired up directly in source.
pub fn assign(def: &PartDef, requests: &[Request], taken: &[usize]) -> Result<Vec<Choice>, Failure> {
    let mut options: Vec<Vec<Choice>> = Vec::new();
    for (i, r) in requests.iter().enumerate() {
        let Some(f) = maps(def, r.interface) else { return Err(Failure::NoFunction { request: i }) };
        let ok = |m: &FunctionMap| {
            r.fixed.iter().all(|(role, pin)| {
                f.roles.iter().position(|x| x == role).is_some_and(|k| m.pins[k] == *pin)
            }) && !m.pins.iter().any(|p| taken.contains(p))
        };
        let mut o: Vec<Choice> = (0..f.maps.len()).filter(|&k| ok(&f.maps[k])).collect();
        if o.is_empty() {
            return Err(Failure::BadPins { request: i });
        }
        // Declaration order is the package author's preference; a locked choice
        // goes first.
        o.sort_by_key(|&k| r.preferred.as_ref() != Some(&f.maps[k].pins));
        options.push(o);
    }
    let map = |i: usize, c: Choice| &maps(def, requests[i].interface).unwrap().maps[c];

    // Most constrained first keeps the search tiny.
    let mut order: Vec<usize> = (0..requests.len()).collect();
    order.sort_by_key(|&i| options[i].len());
    let mut chosen: Vec<Option<Choice>> = vec![None; requests.len()];
    // Deepest set of requests that could be satisfied together plus the one that
    // broke it: that is the conflict worth reporting.
    let mut deepest = 0;

    type Fits<'a> = &'a dyn Fn(usize, Choice, &[Option<Choice>]) -> bool;
    fn go(
        depth: usize,
        order: &[usize],
        options: &[Vec<Choice>],
        chosen: &mut Vec<Option<Choice>>,
        deepest: &mut usize,
        fits: Fits,
    ) -> bool {
        let Some(&i) = order.get(depth) else { return true };
        *deepest = (*deepest).max(depth);
        for &c in &options[i] {
            if fits(i, c, chosen) {
                chosen[i] = Some(c);
                if go(depth + 1, order, options, chosen, deepest, fits) {
                    return true;
                }
                chosen[i] = None;
            }
        }
        false
    }
    let fits = |i: usize, c: Choice, chosen: &[Option<Choice>]| {
        chosen.iter().enumerate().all(|(j, o)| o.is_none_or(|d| compatible(map(i, c), map(j, d))))
    };
    if go(0, &order, &options, &mut chosen, &mut deepest, &fits) {
        Ok(chosen.into_iter().map(Option::unwrap).collect())
    } else {
        Err(Failure::Conflict { requests: order[..=deepest].to_vec() })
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
                    maps: vec![
                        map(&[0, 1], "I2C1", None, Some(("I2C1", 0))),
                        map(&[2, 3], "I2C1", None, Some(("I2C1", 1))),
                    ],
                },
                FunctionDef {
                    interface: Interface::Pwm,
                    roles: vec!["out".into()],
                    maps: vec![
                        map(&[0], "TIM1", Some(1), Some(("TIM1", 0))),
                        map(&[2], "TIM1", Some(1), Some(("TIM1", 1))),
                        map(&[4], "TIM1", Some(2), Some(("TIM1", 0))),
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
            behavior: None,
            through: None,
            drivers: vec![],
            span: None,
        }
    }

    fn req(interface: Interface, label: &str) -> Request {
        Request { interface, label: label.into(), fixed: BTreeMap::new(), preferred: None }
    }

    #[test]
    fn moves_functions_out_of_each_others_way() {
        let def = chip();
        // Greedy would give I2C pins 0/1 and strand the output on whatever is
        // left; pin 0 is demanded by the output here, so I2C must move.
        let mut led = req(Interface::Output, "led");
        led.fixed.insert("pin".into(), 0);
        let got = assign(&def, &[req(Interface::I2c, "bus"), led], &[]).unwrap();
        assert_eq!(got, [1, 0]);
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
        r.preferred = Some(vec![5]);
        assert_eq!(assign(&def, std::slice::from_ref(&r), &[]).unwrap(), [5]);
        assert_eq!(assign(&def, &[r], &[5, 0]).unwrap(), [1]);
        let mut sda = req(Interface::I2c, "bus");
        sda.fixed.insert("sda".into(), 4);
        assert_eq!(assign(&def, &[sda], &[]), Err(Failure::BadPins { request: 0 }));
        assert_eq!(assign(&def, &[req(Interface::Adc, "x")], &[]), Err(Failure::NoFunction { request: 0 }));
    }

    #[test]
    fn one_peripheral_without_channels_serves_one_function() {
        let def = chip();
        let e = assign(&def, &[req(Interface::I2c, "a"), req(Interface::I2c, "b")], &[]);
        assert!(matches!(e, Err(Failure::Conflict { .. })), "{e:?}");
    }
}
