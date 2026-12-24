//! A second blow while the device still deals with the first. The worst of what readers found on finished
//! boards came then: heat after the stop, a supply that comes back while somebody has stopped it, a
//! button after the program has gone on by itself.

use super::acts::What;
use super::attack::{Attack, Cause, During, Move};
use super::device::Feed;
use super::lists::{BEYOND, Facts, LONG_CUT, ROOM};
use nihilo_ir::*;

/// Until the device has done about one blow what it does about it.
const REACTS: f64 = 0.5;
/// A press, where no scenario says how long one lasts.
const PRESS: f64 = 0.1;
/// Long enough for whatever looks once a second.
const HOT: f64 = 1.0;

/// Something that happens to a device: from what it changes until all is as before.
struct Blow {
    name: String,
    /// What it is while something else happens. None if it is over by then.
    meanwhile: Option<String>,
    on: Vec<Move>,
    off: Vec<Move>,
    seconds: f64,
    /// Highest ambient of it.
    celsius: Option<f64>,
    supply: bool,
    uses: Option<What>,
}

impl Facts<'_> {
    /// Each pair of blows in both orders. Two of a kind are no news: a plug that bounces, hammered
    /// buttons and jumps of temperature have attacks of their own.
    pub fn twice(&self, out: &mut Vec<Attack>) {
        let blows = self.blows();
        for (i, first) in blows.iter().enumerate() {
            for (_, second) in blows.iter().enumerate().filter(|(k, _)| *k != i) {
                let over = first.seconds + REACTS;
                let new = |name: String| {
                    let cause = Cause::Twice { what: name.clone(), supply: first.supply || second.supply };
                    let a = Attack::new("second-blow", name, cause).owes(During::Nothing);
                    let hottest = first.celsius.into_iter().chain(second.celsius).reduce(f64::max);
                    Attack { hottest, uses: first.uses.clone().or(second.uses.clone()), ..a }
                };
                let strike = |a: Attack, from: f64| {
                    a.all_at(from, second.on.iter().cloned()).all_at(from + second.seconds, second.off.iter().cloned())
                };
                if first.celsius.is_none() {
                    let a = new(format!("{}, then {}", first.name, second.name));
                    let a = a.all_at(0.0, first.on.iter().cloned()).all_at(first.seconds, first.off.iter().cloned());
                    out.push(strike(a, over));
                }
                if let Some(meanwhile) = &first.meanwhile {
                    let a = new(format!("{meanwhile}, meanwhile {}", second.name)).all_at(0.0, first.on.iter().cloned());
                    out.push(strike(a, over).all_at(over + second.seconds + REACTS, first.off.iter().cloned()));
                }
            }
        }
    }

    fn blows(&self) -> Vec<Blow> {
        let celsius = self.d.limits.ambient_c.max + BEYOND;
        let ambient = |celsius| vec![Move::Ambient { celsius, over: 0.0 }];
        let mut out = vec![Blow {
            name: format!("{} for a while", format_si(celsius, Unit::Celsius)),
            meanwhile: Some(format!("at {}", format_si(celsius, Unit::Celsius))),
            on: ambient(celsius),
            off: ambient(ROOM),
            seconds: HOT,
            celsius: Some(celsius),
            supply: false,
            uses: None,
        }];
        // One that a computer gives, and one that is always there.
        let feeds = [true, false].into_iter().filter_map(|usb| self.surface.feeds.iter().find(|f| f.usb == usb));
        out.extend(feeds.map(|f: &Feed| Blow {
            name: format!("{} away and back", f.name),
            meanwhile: None,
            on: vec![f.unplug(self.d, true)],
            off: vec![f.unplug(self.d, false)],
            seconds: LONG_CUT,
            celsius: None,
            supply: true,
            uses: None,
        }));
        // The one that a scenario presses does something.
        let pressed = |part: PartId| self.pressed.iter().find(|(p, ..)| *p == part).map(|p| p.2);
        let buttons = &self.surface.buttons;
        if let Some(b) = buttons.iter().find(|b| pressed(b.part).is_some()).or(buttons.first()) {
            let press = |value| vec![Move::Set { part: b.part, stimulus: b.press.clone(), value, over: 0.0 }];
            out.push(Blow {
                name: format!("{} pressed", b.name),
                meanwhile: Some(format!("{} held", b.name)),
                on: press(1.0),
                off: press(0.0),
                seconds: pressed(b.part).unwrap_or(PRESS).min(HOT),
                celsius: None,
                supply: false,
                uses: Some(What::Turns(b.part, b.press.clone())),
            });
        }
        out
    }
}
