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
    straight_mm: f64,
}

/// One warning for each plug, about the contact that is worst off.
pub fn check(s: &Scene, out: &mut Diags) {
    let mut worst: BTreeMap<PartId, Vec<Far>> = BTreeMap::new();
    for net in place::struck(s.d) {
        let ways = Ways::new(s, net.net);
        for &plug in &net.plugs {
            let pins = s.d.parts[plug].pins.iter().enumerate().filter(|(_, n)| **n == Some(net.net)).map(|(pin, _)| pin);
            for contact in pins.map(|pin| PinRef { part: plug, pin }) {
                let far = |clamp: &PartId| {
                    let (mm, straight_mm) = between(s, &ways, net.net, contact, *clamp)?;
                    Some(Far { contact, clamp: *clamp, mm, straight_mm })
                };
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
            "a spark into {contact} runs through {} mm of copper before {}, {} mm away, takes it: what is connected gets the volts that build up on the way",
            short(far.mm),
            clamp.path,
            short(far.straight_mm)
        );
        let help = format!("write `place {} near {plug} within 4mm`, or give {plug} a part of its own for it", clamp.path);
        let diag = Diag::warning("F032", text).about(contact).about(clamp.path.clone()).at_opt(clamp.origin.as_ref());
        out.push(diag.help(help).data(json!({ "is_mm": far.mm, "straight_mm": far.straight_mm, "wanted_mm": SPARK_MM })));
    }
}

/// Of a package: pins between which the chip conducts only while an input is high, or only while it is low.
pub const OPENS: [&str; 2] = ["open-while-low", "open-while-high"];
/// A diode behind a switch may be so far away before that is told. Makers write `physically close` and no number: an estimate, that of
/// [`SPARK_MM`], for a chip that lets go cuts some amperes within a fraction of a microsecond.
const KICK_MM: f64 = 10.0;

/// The current of a cable or a motor flows on when a switch in the supply opens, through a diode from ground. Far from the switch the
/// copper up to there kicks as well. A note for each switch whose closest diode stands there.
pub fn kicks(s: &Scene, out: &mut Diags) {
    let d = s.d;
    for (switch, p) in d.parts.iter().enumerate().filter(|(i, _)| d.def(*i).on_board()) {
        let said = OPENS.iter().filter_map(|word| p.options.get(*word)).flat_map(|text| text.split(';'));
        for output in said.filter_map(|x| x.split(':').next()?.split_whitespace().nth(1)).filter_map(|n| d.def(switch).pin(n)) {
            let Some(net) = p.pins[output].filter(|n| *n != d.ground) else { continue };
            let takes = |part: &PartId| {
                let at = |node: &Node| if let Node::Pin(pin) = node { d.parts[*part].pins[*pin] } else { None };
                let way = |e: &Element| e.kind == ElementKind::Diode && at(&e.nodes[0]) == Some(d.ground) && at(&e.nodes[1]) == Some(net);
                d.def(*part).class == PartClass::Diode && d.def(*part).on_board() && d.parts[*part].elements.iter().any(way)
            };
            let ways = Ways::new(s, net);
            let contact = PinRef { part: switch, pin: output };
            let far = (0..d.parts.len()).filter(takes).filter_map(|x| Some((between(s, &ways, net, contact, x)?.0, x)));
            let Some((mm, diode)) = far.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| x.0 > KICK_MM) else { continue };
            let (name, pin) = (&d.parts[diode].path, d.pin_path(contact));
            let text = format!(
                "{} mm of copper lie between {pin} and {name}, which takes the current that flows on when {} opens: {pin} is pulled below ground by what builds up on the way",
                short(mm),
                p.path
            );
            let help = format!("write `place {name} near {pin} within 5mm`");
            let diag = Diag::note("F033", text).about(pin).about(name.clone()).at_opt(d.parts[diode].origin.as_ref());
            out.push(diag.help(help).data(json!({ "is_mm": mm, "wanted_mm": KICK_MM })));
        }
    }
}

/// Millimetres from the contact to the closest pad of the clamp, along the copper and straight. An area is taken to lead straight there,
/// which is the least that it can be. `None` where no copper does: that is another fault.
fn between(s: &Scene, ways: &Ways, net: NetId, contact: PinRef, clamp: PartId) -> Option<(f64, f64)> {
    let ends = |is: &dyn Fn(PartId, &Pad) -> bool| {
        let layers = s.copper.iter().enumerate().flat_map(|(layer, all)| all.iter().enumerate().map(move |(i, c)| (layer, i, c)));
        let own = layers.filter(|(.., c)| matches!(c.what, What::Pad(part, k) if is(part, &s.d.footprint(part).pads[k])));
        own.map(|(layer, i, c)| ((layer, i), c.bounds.middle())).collect::<Vec<_>>()
    };
    let from = ends(&|part, pad| part == contact.part && s.d.pad_pin(part, pad) == Some(contact));
    let to = ends(&|part, pad| part == clamp && s.d.pad_net(part, pad) == Some(net));
    let all = from.iter().flat_map(|a| to.iter().map(move |b| nihilo_geom::length((a.1.0 - b.1.0, a.1.1 - b.1.1))));
    let straight = all.min_by(f64::total_cmp)?;
    if s.l.pours.iter().any(|p| p.net == net) {
        return Some((straight, straight));
    }
    let pads = |all: &[((usize, usize), nihilo_geom::Point)]| all.iter().map(|e| e.0).collect::<Vec<_>>();
    ways.between(&pads(&from), &pads(&to)).map(|w| (w.mm, straight))
}
