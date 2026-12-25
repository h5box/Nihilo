//! Whether what takes a spark stands where the spark comes in.

use super::fault::short;
use super::pairs::way::Ways;
use super::scene::{Scene, What};
use nihilo_geom::place::{self, SPARK_MM};
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// A contact, the closest part that takes its sparks, and the copper between them.
struct Far {
    contact: PinRef,
    clamp: PartId,
    mm: f64,
}

/// One warning for each plug, about the contact that is worst off.
pub fn check(s: &Scene, out: &mut Diags) {
    let mut worst: BTreeMap<PartId, Vec<Far>> = BTreeMap::new();
    for net in place::struck(s.d) {
        let ways = Ways::new(s, net.net);
        for &plug in &net.plugs {
            let pins = s.d.parts[plug].pins.iter().enumerate().filter(|(_, n)| **n == Some(net.net)).map(|(pin, _)| pin);
            for contact in pins.map(|pin| PinRef { part: plug, pin }) {
                let far = |clamp: &PartId| Some(Far { contact, clamp: *clamp, mm: between(s, &ways, net.net, contact, *clamp)? });
                let closest = net.clamps.iter().filter_map(far).min_by(|a, b| a.mm.total_cmp(&b.mm));
                worst.entry(plug).or_default().extend(closest.filter(|f| f.mm > SPARK_MM));
            }
        }
    }
    let d = s.d;
    for far in worst.values().filter_map(|all| all.iter().max_by(|a, b| a.mm.total_cmp(&b.mm))) {
        let (contact, clamp) = (d.pin_path(far.contact), &d.parts[far.clamp]);
        let plug = &d.parts[far.contact.part].path;
        let text = format!(
            "a spark into {contact} runs through {} mm of copper before {} takes it: what is connected gets the volts that build up on the way",
            short(far.mm),
            clamp.path
        );
        let help = format!("write `place {} near {plug} within 4mm`, or give {plug} a part of its own for it", clamp.path);
        let diag = Diag::warning("F032", text).about(contact).about(clamp.path.clone()).at_opt(clamp.origin.as_ref());
        out.push(diag.help(help).data(json!({ "is_mm": far.mm, "wanted_mm": SPARK_MM })));
    }
}

/// Millimetres from the contact to the closest pad of the clamp. An area is taken to lead straight there,
/// which is the least that it can be. `None` where no copper does: that is another fault.
fn between(s: &Scene, ways: &Ways, net: NetId, contact: PinRef, clamp: PartId) -> Option<f64> {
    let ends = |is: &dyn Fn(PartId, &Pad) -> bool| {
        let layers = s.copper.iter().enumerate().flat_map(|(layer, all)| all.iter().enumerate().map(move |(i, c)| (layer, i, c)));
        let own = layers.filter(|(.., c)| matches!(c.what, What::Pad(part, k) if is(part, &s.d.footprint(part).pads[k])));
        own.map(|(layer, i, c)| ((layer, i), c.bounds.middle())).collect::<Vec<_>>()
    };
    let from = ends(&|part, pad| part == contact.part && s.d.pad_pin(part, pad) == Some(contact));
    let to = ends(&|part, pad| part == clamp && s.d.pad_net(part, pad) == Some(net));
    if s.l.pours.iter().any(|p| p.net == net) {
        let all = from.iter().flat_map(|a| to.iter().map(move |b| nihilo_geom::length((a.1.0 - b.1.0, a.1.1 - b.1.1))));
        return all.min_by(f64::total_cmp);
    }
    let pads = |all: &[((usize, usize), nihilo_geom::Point)]| all.iter().map(|e| e.0).collect::<Vec<_>>();
    ways.between(&pads(&from), &pads(&to)).map(|w| w.mm)
}
