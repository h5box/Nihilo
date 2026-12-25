//! Distances by voltage as KiCad's own rules, for a net class knows neither layers nor pads.

use nihilo_geom::classes::{Between, HIGH_VOLTS, spacing_mm, volts_between};
use nihilo_ir::*;
use std::fmt::Write;

/// The nets that reach the same voltage.
struct Level<'a> {
    volts: f64,
    nets: Vec<(NetId, &'a str)>,
}

/// The text of `<name>.kicad_dru`. None when no net has a voltage that asks for more than the
/// ordinary clearance.
pub fn rules(d: &Design) -> Option<String> {
    let mut levels: Vec<Level> = Vec::new();
    for (id, net) in d.nets.iter().enumerate() {
        let Some(volts) = net.reaches_volts() else { continue };
        match levels.iter_mut().find(|l| l.volts == volts) {
            Some(level) => level.nets.push((id, &net.name)),
            None => levels.push(Level { volts, nets: vec![(id, &net.name)] }),
        }
    }
    // Volts, the condition, what it is called.
    let mut asked: Vec<(f64, String, String)> = Vec::new();
    for (i, a) in levels.iter().enumerate() {
        if a.volts.abs() > HIGH_VOLTS {
            asked.push((a.volts.abs(), one_of("A", a), format!("{} V", a.volts)));
        }
        for b in levels[i + 1..].iter().filter(|b| a.volts * b.volts < 0.0) {
            let volts = volts_between(d, a.nets[0].0, b.nets[0].0);
            if volts > HIGH_VOLTS {
                asked.push((volts, format!("{} && {}", one_of("A", a), one_of("B", b)), format!("{} V to {} V", a.volts, b.volts)));
            }
        }
    }
    if asked.is_empty() {
        return None;
    }
    // The last rule that fits counts, so what asks for more comes later, and pads last.
    asked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::from("(version 1)\n");
    let own = d.board.rules.clearance_mm;
    let mut rule = |name: String, layer: &str, condition: &str, mm: f64| {
        if mm > own {
            let _ =
                write!(out, "(rule \"{name}\"\n  (layer {layer})\n  (condition \"{condition}\")\n  (constraint clearance (min {mm}mm)))\n");
        }
    };
    let pads = "A.Type == 'Pad' && B.Type == 'Pad'";
    for (volts, condition, name) in &asked {
        rule(format!("{name}, inside"), "inner", condition, spacing_mm(*volts, Between::Inside));
        rule(format!("{name}, outside"), "outer", condition, spacing_mm(*volts, Between::Covered));
    }
    for (volts, condition, name) in &asked {
        rule(format!("{name}, pads"), "outer", &format!("{pads} && {condition}"), spacing_mm(*volts, Between::Bare));
    }
    // The tracks that leave its pins are as close to the next one. KiCad cannot say how far from
    // the pin: our own check does.
    let track = "A.Type == 'Track' && B.Type == 'Pad'";
    for name in crowded(d) {
        let _ = write!(
            out,
            "(rule \"tracks from the pins of {name}\"\n  (condition \"{track} && B.intersectsCourtyard('{name}') && A.intersectsCourtyard('{name}')\")\n  (constraint clearance (min {own}mm)))\n",
        );
    }
    // How far the pads of a part are apart is up to its maker.
    let _ = write!(
        out,
        "(rule \"pads of one part\"\n  (condition \"{pads} && A.Parent == B.Parent\")\n  (constraint clearance (min {}mm)))\n",
        own
    );
    Some(out)
}

/// Parts with two pins that stand closer to each other than the volts between them ask for.
fn crowded(d: &Design) -> Vec<String> {
    let is_crowded = |part: PartId| {
        let pads = &d.footprint(part).pads;
        let copper = |p: &Pad| nihilo_geom::Shape::rect((p.x, p.y), (p.w, p.h), 0.0, 0.0);
        pads.iter().enumerate().any(|(i, a)| {
            pads[..i].iter().any(|b| {
                let (Some(x), Some(y)) = (d.pad_net(part, a), d.pad_net(part, b)) else { return false };
                let must = spacing_mm(volts_between(d, x, y), Between::Covered);
                x != y && must > 0.0 && copper(a).distance(&copper(b)) < must + d.board.rules.track_mm
            })
        })
    };
    d.real_parts().filter(|(part, _)| is_crowded(*part)).map(|(_, part)| part.refdes.clone()).collect()
}

fn one_of(item: &str, level: &Level) -> String {
    let names: Vec<String> = level.nets.iter().map(|(_, name)| format!("{item}.NetName == '{name}'")).collect();
    format!("({})", names.join(" || "))
}
