//! Supplies that come and go while a device is at work, as the charger of one with a cell of its own.
//! A scenario may plug them in and take them away in front of every attack: that restarts nothing, so it
//! helps no device that is stuck.

use super::attack::{Cause, Start};
use super::bench::Bench;
use super::device::{Feed, Surface, rails};
use super::first_look;
use super::lists::Facts;
use super::proof::{Proof, moved};
use super::stand::Stand;
use crate::crew::Watch;
use nihilo_ir::*;

/// Below this share of its voltage a supply is gone.
const GONE: f64 = 0.5;

/// Notes at each feed which scenarios may move it.
pub fn learn<'a>(
    d: &Design,
    surface: &mut Surface,
    bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>,
    w: &mut Watch,
) -> Result<(), Diags> {
    for sc in &d.scenarios {
        let gone: Vec<PartId> = moved(d, sc, &surface.feeds).iter().map(|f| f.part).collect();
        if gone.is_empty() || surface.feeds.iter().all(|f| gone.contains(&f.part)) {
            continue;
        }
        w.say(format!("watching whether the device stays at work while `{}` moves its supplies", sc.name));
        let mut feeds = surface.found_by(d, sc).feeds;
        let note = |feeds: &mut [Feed]| feeds.iter_mut().filter(|f| gone.contains(&f.part)).for_each(|f| f.goes.push(sc.name.clone()));
        note(&mut feeds);
        let proof = Proof::new(d, sc, &feeds);
        let stand = Stand::told(bench(sc.nodes, sc.chain.filter(|_| sc.nodes > 1)), feeds, proof.clone(), w)?;
        let r = w.waits(&format!("playing `{}`", sc.name), || stand.undisturbed(Start::Working(0.0), |run| proof.run(d, run, &[])))??;
        if stays_at_work(d, &surface.feeds, &r) {
            note(&mut surface.feeds);
        }
    }
    Ok(())
}

/// Whether no supply of a processor went; without a processor, no supply but those that come from outside.
fn stays_at_work(d: &Design, feeds: &[Feed], r: &SimReport) -> bool {
    let fed_by = |net: NetId| {
        d.pins_on(net)
            .filter(|(r, _)| d.def(r.part).class == PartClass::Mcu)
            .any(|(r, _)| d.def(r.part).pins[r.pin].kind == PinKind::PowerIn)
    };
    let of_chips: Vec<_> = rails(d).filter(|(net, ..)| fed_by(*net)).collect();
    let inner = rails(d).filter(|(net, ..)| feeds.iter().all(|f| f.net != *net));
    let all = if of_chips.is_empty() { inner.collect() } else { of_chips };
    all.iter().all(|(net, _, volts)| r.nodes.iter().all(|n| n.nets[*net].min_volts > GONE * volts))
}

/// For each feed that is not there all the time in the judge the first scenario in which it is, and which can judge.
pub fn plugged_in<'a>(
    d: &Design,
    surface: &Surface,
    judge: &Proof,
    ranked: &[&Scenario],
    bench: &impl Fn(usize, Option<PartId>) -> Bench<'a>,
    w: &mut Watch,
) -> Result<Vec<(String, Stand<'a>)>, Diags> {
    let mut out = Vec::new();
    for f in surface.feeds.iter().filter(|f| judge.moves.contains(&f.part)) {
        for sc in ranked.iter().filter(|sc| moved(d, sc, &surface.feeds).iter().all(|m| m.part != f.part)) {
            w.say(format!("watching the undisturbed device in scenario `{}`, where {} is plugged in", sc.name, f.name));
            let stand = first_look(d, surface, bench, sc, w)?;
            if stand.proof.tells(&stand.proof.again) {
                out.push((f.name.clone(), stand));
                break;
            }
        }
    }
    Ok(out)
}

impl Facts<'_> {
    /// What happens to a supply is judged while that is there.
    pub fn at_the_charger(&self, out: &mut [super::attack::Attack]) {
        for a in out.iter_mut().filter(|a| a.measure.is_none()) {
            let Cause::Supply { feed } = &a.cause else { continue };
            a.measure = self.plugged.iter().find(|(name, _)| name == feed).map(|(_, scenario)| scenario.clone());
        }
    }
}
